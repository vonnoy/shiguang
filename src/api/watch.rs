//! 一起看（同步放映）接口：
//! - POST /api/watch/rooms             创建房间（TV 端用；返回 control_key、片单快照与初始状态）
//! - GET  /api/watch/rooms/{code}      房间公开信息（状态 + 片单，不含控制密钥）
//! - GET  /api/watch/rooms/{code}/ws   WebSocket：首帧下发 init，之后广播 state；带 `?key=` 可发遥控指令

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Utc;
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{
    WatchClientMessage, WatchCreateRequest, WatchCreateResponse, WatchRoomInfo, WatchServerMessage,
};
use crate::service::watch::{WatchService, now_ms};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    /// 控制密钥（只有 TV 创建者与扫码的手机持有；不带或错误时以跟看身份加入）
    pub key: Option<String>,
}

/// 服务器检测到的局域网访问地址（与后台「手机访问二维码」一致：HTTP + 开启 HTTPS 时的 HTTPS）。
fn lan_urls(state: &AppState) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(ip) = crate::tls::detect_lan_ip() {
        urls.push(format!("http://{ip}:{}", state.config.port));
        if state.config.https_port > 0 {
            urls.push(format!("https://{ip}:{}", state.config.https_port));
        }
    }
    urls
}

/// POST /api/watch/rooms：按 TV 片单来源生成片单快照并创建房间。
pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<WatchCreateRequest>,
) -> ApiResult<WatchCreateResponse> {
    let _timing_step = crate::timing::Step::new("api::watch::create");
    let viewer = crate::api::viewer_from_headers(&headers);
    let source = body.source.trim();
    let source = if source.is_empty() { "auto" } else { source };
    let playlist = state
        .services
        .tv
        .playlist(source, viewer.as_deref(), Utc::now().timestamp())
        .await?;
    let mut resp = state.services.watch.create(playlist.items)?;
    resp.lan_urls = lan_urls(&state);
    Ok(ApiResponse::ok(resp))
}

/// GET /api/watch/rooms/{code}：房间公开信息。
pub async fn room(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> ApiResult<WatchRoomInfo> {
    let _timing_step = crate::timing::Step::new("api::watch::room");
    Ok(ApiResponse::ok(state.services.watch.info(&code)?))
}

/// GET /api/watch/rooms/{code}/ws：升级为 WebSocket 同步放映连接。
pub async fn ws(
    State(state): State<AppState>,
    Path(code): Path<String>,
    Query(query): Query<WsQuery>,
    upgrade: WebSocketUpgrade,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::watch::ws");
    // 升级前先确认房间存在：不存在时直接返回统一 JSON 404，而不是先 101 再断开
    state.services.watch.info(&code)?;
    let watch = Arc::clone(&state.services.watch);
    let key = query.key;
    Ok(upgrade.on_upgrade(move |socket| async move {
        handle_socket(socket, watch, code, key).await;
    }))
}

/// 连接断开时保证在线计数归零（包括提前 return 的分支）。
struct LeaveGuard {
    watch: Arc<WatchService>,
    code: String,
}

impl Drop for LeaveGuard {
    fn drop(&mut self) {
        self.watch.leave(&self.code);
    }
}

async fn send_json(
    sender: &mut SplitSink<WebSocket, Message>,
    msg: &WatchServerMessage,
) -> Result<(), axum::Error> {
    let Ok(text) = serde_json::to_string(msg) else {
        return Ok(());
    };
    sender.send(Message::Text(text.into())).await
}

async fn handle_socket(
    socket: WebSocket,
    watch: Arc<WatchService>,
    code: String,
    key: Option<String>,
) {
    let (mut sender, mut receiver) = socket.split();
    let joined = match watch.join(&code, key.as_deref(), now_ms()) {
        Ok(j) => j,
        Err(err) => {
            let _ = send_json(
                &mut sender,
                &WatchServerMessage::Error {
                    message: err.message(),
                },
            )
            .await;
            let _ = sender.close().await;
            return;
        }
    };
    let _guard = LeaveGuard {
        watch: Arc::clone(&watch),
        code: code.clone(),
    };
    let init = WatchServerMessage::Init {
        code: code.clone(),
        role: if joined.controller {
            "control"
        } else {
            "follow"
        }
        .to_string(),
        state: joined.state,
        playlist: (*joined.playlist).clone(),
        server_now: joined.server_now,
    };
    if send_json(&mut sender, &init).await.is_err() {
        return;
    }

    let mut rx = joined.rx;
    let mut ping = tokio::time::interval(Duration::from_secs(20));
    ping.tick().await; // 跳过启动时的立即 tick

    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str::<WatchClientMessage>(text.as_str()) {
                            Ok(WatchClientMessage::Cmd { action, index, position_ms }) => {
                                if let Err(err) = watch.command(
                                    &code,
                                    key.as_deref(),
                                    action,
                                    index,
                                    position_ms,
                                    now_ms(),
                                ) {
                                    let _ = send_json(
                                        &mut sender,
                                        &WatchServerMessage::Error { message: err.message() },
                                    )
                                    .await;
                                }
                            }
                            Ok(WatchClientMessage::Sync) => {
                                // 重连 / 消息积压后重新对齐到最新状态
                                if let Ok(info) = watch.info(&code) {
                                    let _ = send_json(
                                        &mut sender,
                                        &WatchServerMessage::State {
                                            state: info.state,
                                            server_now: info.server_now,
                                        },
                                    )
                                    .await;
                                }
                            }
                            Err(_) => {
                                let _ = send_json(
                                    &mut sender,
                                    &WatchServerMessage::Error {
                                        message: "无法识别的消息格式".to_string(),
                                    },
                                )
                                .await;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if sender.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
            broadcast = rx.recv() => {
                match broadcast {
                    Ok(msg) => {
                        if send_json(&mut sender, &msg).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        if let Ok(info) = watch.info(&code) {
                            let msg = WatchServerMessage::State {
                                state: info.state,
                                server_now: info.server_now,
                            };
                            if send_json(&mut sender, &msg).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ping.tick() => {
                if sender.send(Message::Ping(bytes::Bytes::new())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = sender.close().await;
}
