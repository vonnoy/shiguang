//! 多端上传接口（/api/upload/*）：
//! - 口令登录/会话（独立上传口令，未设置时回退后台口令；都未设置时保持开放）
//! - 秒传预检查（按 SHA-256 命中已有媒体）
//! - 流式 multipart 上传：内容哈希、魔数校验、重复内容复用已有文件、并发限制与磁盘空间检查
//!
//! 字段：可选 `path`（下一个文件的相对路径）、`hash`（客户端预计算哈希）、`files`/`file`（文件内容）。

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Extension, Multipart, Path, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::api::response::{ApiResponse, ApiResult};
use crate::client_ip::ClientInfo;
use crate::error::AppError;
use crate::models::{
    ChunkInitResponse, ChunkProgressResponse, UploadCheckResponse, UploadErrorItem, UploadResponse,
    UploadedFile,
};
use crate::service::auth::{Role, clear_cookie, session_cookie};
use crate::service::hash::hex_encode;
use crate::service::upload::{CHUNK_SIZE, MAX_UPLOAD_BYTES, media_magic_ok};
use crate::state::AppState;

/// 单次 multipart 请求最多处理多少个文件字段（防止一个请求夹带无限文件）。
const MAX_FILES_PER_REQUEST: usize = 1000;

pub fn router(state: AppState) -> Router<AppState> {
    let public = Router::new()
        .route("/session", get(session_status))
        .route("/login", post(login))
        .route("/logout", post(logout));
    let protected = Router::new()
        .route("/", post(upload).layer(DefaultBodyLimit::disable()))
        .route("/check", post(check_duplicate))
        .route("/chunk/init", post(chunk_init))
        .route(
            "/chunk/{id}",
            post(chunk_append)
                .delete(chunk_cancel)
                .layer(DefaultBodyLimit::max((CHUNK_SIZE * 2) as usize)),
        )
        .route("/chunk/{id}/complete", post(chunk_complete))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_upload,
        ));
    public.merge(protected)
}

/// 上传接口鉴权：配置了口令时要求有效上传会话（Cookie 或 X-Upload-Password），否则放行。
async fn require_upload(
    State(state): State<AppState>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    // 单 IP 请求频率限制（拿不到对端地址时跳过，如单元测试 oneshot）
    let ip = req.extensions().get::<ClientInfo>().and_then(|c| c.ip);
    if let Err(err) = state.services.upload.check_rate(ip) {
        return err.into_response();
    }
    if !state.services.auth.upload_required() {
        return next.run(req).await;
    }
    if state
        .services
        .auth
        .is_authenticated(Role::Upload, req.headers())
    {
        return next.run(req).await;
    }
    AppError::Unauthorized("需要上传口令".to_string()).into_response()
}

async fn session_status(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::upload::session_status");
    let required = state.services.auth.upload_required();
    let authenticated = !required || state.services.auth.is_authenticated(Role::Upload, &headers);
    Ok(ApiResponse::ok(json!({
        "required": required,
        "authenticated": authenticated,
    })))
}

#[derive(Debug, Deserialize)]
struct PasswordBody {
    password: String,
}

async fn login(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    Json(body): Json<PasswordBody>,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::upload::login");
    if !state.services.auth.upload_required() {
        return Ok(ApiResponse::ok(json!({ "ok": true })).into_response());
    }
    let client = client.map(|Extension(c)| c).unwrap_or_default();
    let token = state
        .services
        .auth
        .login_from(Role::Upload, &body.password, client.ip)?;
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&session_cookie(Role::Upload, &token, client.https)) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}

async fn logout(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    headers: HeaderMap,
) -> Response {
    let _timing_step = crate::timing::Step::new("api::upload::logout");
    let https = client.map(|Extension(c)| c.https).unwrap_or(false);
    state.services.auth.logout(Role::Upload, &headers);
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&clear_cookie(Role::Upload, https)) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

#[derive(Debug, Deserialize)]
struct CheckBody {
    hash: String,
}

fn normalize_hash(raw: &str) -> Result<String, AppError> {
    let h = raw.trim().to_ascii_lowercase();
    if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest("哈希格式不正确".to_string()));
    }
    Ok(h)
}

/// 秒传预检查：内容哈希已存在则直接返回已有文件信息，客户端无需上传。
async fn check_duplicate(
    State(state): State<AppState>,
    Json(body): Json<CheckBody>,
) -> ApiResult<UploadCheckResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::check_duplicate");
    let hash = normalize_hash(&body.hash)?;
    let hit = state.services.upload.find_duplicate(&hash).await?;
    Ok(ApiResponse::ok(match hit {
        Some(h) => UploadCheckResponse {
            exists: true,
            file: Some(h.into_uploaded(String::new(), true)),
        },
        None => UploadCheckResponse {
            exists: false,
            file: None,
        },
    }))
}

pub async fn upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<UploadResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::upload");
    let upload_service = &state.services.upload;
    // 并发槽位：同时处理的上传请求数受限，超出排队等待
    let _slot = upload_service.acquire_slot().await?;
    upload_service.check_free_space()?;

    let mut pending_path: Option<String> = None;
    let mut pending_hash: Option<String> = None;
    let mut uploaded: Vec<UploadedFile> = Vec::new();
    let mut errors: Vec<UploadErrorItem> = Vec::new();
    let mut duplicates = 0usize;
    let mut new_files = 0usize;
    let mut file_fields = 0usize;

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                return Err(AppError::BadRequest(format!("上传数据格式不正确：{e}")));
            }
        };
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "path" {
            pending_path = field
                .text()
                .await
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            continue;
        }
        if field_name == "hash" {
            pending_hash = field
                .text()
                .await
                .ok()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            continue;
        }
        if field_name != "files" && field_name != "file" {
            continue;
        }
        file_fields += 1;
        if file_fields > MAX_FILES_PER_REQUEST {
            return Err(AppError::BadRequest(format!(
                "单次上传文件数过多（最多 {MAX_FILES_PER_REQUEST} 个）"
            )));
        }

        let original_name = field.file_name().unwrap_or("").to_string();
        let preferred = pending_path.take();
        let expected_hash = pending_hash.take();
        let original = preferred.clone().unwrap_or_else(|| original_name.clone());
        let mut field = field;

        let (target, mut file) = match upload_service
            .create_partial(preferred.as_deref(), &original_name)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                // 把这一字段剩余数据读掉，再继续处理后面的文件
                while let Ok(Some(_)) = field.chunk().await {}
                let msg = match e {
                    AppError::BadRequest(m) => m,
                    other => other.to_string(),
                };
                errors.push(UploadErrorItem {
                    original,
                    error: msg,
                });
                continue;
            }
        };

        let mut size: u64 = 0;
        let mut head: Vec<u8> = Vec::with_capacity(64);
        let mut hasher = Sha256::new();
        let mut fail: Option<String> = None;
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    size += chunk.len() as u64;
                    if size > MAX_UPLOAD_BYTES {
                        fail = Some("文件超过大小上限（4 GB）".to_string());
                        break;
                    }
                    if head.len() < 64 {
                        let take = (64 - head.len()).min(chunk.len());
                        head.extend_from_slice(&chunk[..take]);
                    }
                    hasher.update(&chunk);
                    if let Err(e) = file.write_all(&chunk).await {
                        fail = Some(format!("写入文件失败：{e}"));
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    fail = Some(format!("接收上传数据失败：{e}"));
                    break;
                }
            }
        }
        if fail.is_none() && !media_magic_ok(&target.file_name, &head) {
            fail = Some("文件内容与扩展名不符".to_string());
        }
        let content_hash = if fail.is_none() {
            let h = hex_encode(&hasher.finalize());
            if let Some(expected) = expected_hash.as_deref()
                && !expected.eq_ignore_ascii_case(&h)
            {
                fail = Some("文件内容校验失败（哈希不一致）".to_string());
            }
            Some(h)
        } else {
            None
        };
        if fail.is_none()
            && let Err(e) = file.flush().await
        {
            fail = Some(format!("写入文件失败：{e}"));
        }
        drop(file);

        if let Some(err) = fail {
            upload_service.discard_partial(&target).await;
            errors.push(UploadErrorItem {
                original,
                error: err,
            });
            continue;
        }

        // 重复内容：不再落盘，返回已有文件信息（提示重复并复用）
        let hash = content_hash.unwrap_or_default();
        if let Some(hit) = upload_service.find_duplicate(&hash).await? {
            upload_service.discard_partial(&target).await;
            duplicates += 1;
            tracing::info!(original = %original, hash = %hash, existing = %hit.path, "上传内容重复，复用已有文件");
            uploaded.push(hit.into_uploaded(original, false));
            continue;
        }
        let _quota_guard = match upload_service.reserve_quota(size).await {
            Ok(guard) => guard,
            Err(e) => {
                upload_service.discard_partial(&target).await;
                let msg = match e {
                    AppError::InsufficientStorage(m) => m,
                    other => other.to_string(),
                };
                errors.push(UploadErrorItem {
                    original,
                    error: msg,
                });
                continue;
            }
        };

        if let Err(e) = upload_service.finalize(&target).await {
            upload_service.discard_partial(&target).await;
            let msg = match e {
                AppError::BadRequest(m) => m,
                other => other.to_string(),
            };
            errors.push(UploadErrorItem {
                original,
                error: msg,
            });
            continue;
        }
        upload_service.register_hash(&hash, &target, size);
        new_files += 1;
        tracing::info!(path = %target.rel_path, size, hash = %hash, "收到上传文件");
        uploaded.push(UploadedFile {
            original,
            path: target.rel_path,
            name: target.file_name,
            size,
            duplicate: false,
            instant: false,
            media_id: None,
        });
    }

    if !uploaded.is_empty() || !errors.is_empty() {
        tracing::info!(
            uploaded = uploaded.len(),
            duplicates,
            failed = errors.len(),
            "上传请求处理完成"
        );
    }
    if new_files > 0 {
        state.services.scanner.ensure_scan_soon();
    }
    Ok(ApiResponse::ok(UploadResponse {
        uploaded,
        errors,
        duplicates,
    }))
}

#[derive(Debug, Deserialize)]
struct ChunkInitBody {
    name: String,
    #[serde(default)]
    path: Option<String>,
    size: u64,
    fingerprint: String,
    #[serde(default)]
    hash: Option<String>,
}

async fn chunk_init(
    State(state): State<AppState>,
    Json(body): Json<ChunkInitBody>,
) -> ApiResult<ChunkInitResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_init");
    state.services.upload.check_free_space()?;
    state.services.upload.check_quota(0).await?;
    let hash = match body.hash.as_deref() {
        Some(h) if !h.trim().is_empty() => Some(normalize_hash(h)?),
        _ => None,
    };
    let fingerprint = body.fingerprint.trim();
    if fingerprint.is_empty() || fingerprint.len() > 200 {
        return Err(AppError::BadRequest("缺少合法的文件指纹".to_string()));
    }
    let resp = state
        .services
        .upload
        .init_chunk(
            body.path.as_deref(),
            &body.name,
            body.size,
            fingerprint,
            hash.as_deref(),
        )
        .await?;
    Ok(ApiResponse::ok(resp))
}

async fn chunk_append(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(request_started): Extension<crate::timing::RequestStarted>,
    body: Bytes,
) -> ApiResult<ChunkProgressResponse> {
    // 请求体已被完整接收：receive_ms 是网络传输耗时，process_ms 是落盘耗时；
    // 二者拆开后在日志里可以一眼区分「上行慢」还是「磁盘慢」。
    let receive_ms = request_started.elapsed_ms();
    let process_started = std::time::Instant::now();
    let _timing_step = crate::timing::Step::new("api::upload::chunk_append");
    let offset = headers
        .get("x-chunk-offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .ok_or_else(|| AppError::BadRequest("缺少合法的 X-Chunk-Offset".to_string()))?;
    let new_offset = state
        .services
        .upload
        .append_chunk(&id, offset, &body)
        .await?;
    tracing::debug!(
        target: "shiguang::timing",
        event = "upload.chunk.appended",
        request_id = %crate::timing::current_request_id(),
        upload_id = %id,
        offset,
        bytes = body.len(),
        new_offset,
        receive_ms,
        process_ms = crate::timing::to_millis(process_started.elapsed()),
        "upload chunk appended"
    );
    Ok(ApiResponse::ok(ChunkProgressResponse {
        offset: new_offset,
    }))
}

async fn chunk_complete(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<UploadResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_complete");
    let done = state.services.upload.complete_chunk(&id).await?;
    if done.new_file {
        state.services.scanner.ensure_scan_soon();
    }
    Ok(ApiResponse::ok(UploadResponse {
        duplicates: usize::from(done.duplicate),
        uploaded: vec![done.uploaded],
        errors: Vec::new(),
    }))
}

async fn chunk_cancel(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_cancel");
    state.services.upload.cancel_chunk(&id).await?;
    Ok(ApiResponse::ok(()))
}
