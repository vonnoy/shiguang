//! HTTP 之外的额外服务：HTTPS（HTTP/1.1 + HTTP/2）、HTTP/3（QUIC）、自动备份调度、数据库周期维护，
//! 以及主 HTTP 服务（`axum::serve`）的启动与退出信号衔接。
//!
//! 原则：HTTPS / HTTP3 属于增强项，任何一步失败都只记录 warning，不影响主 HTTP 服务继续提供。

use tokio::task::JoinHandle;

use super::shutdown::{ShutdownKind, shutdown_signal};
use crate::config::Config;
use crate::state::AppState;
use crate::{http3, repository, router, tls};

/// 后台服务句柄集合。退出时：先通过 `h3_shutdown` 通知 HTTP/3 优雅关闭，
/// 再 abort 其余任务（备份调度 / 数据库维护 / HTTPS 监听）。
pub(super) struct Servers {
    pub(super) handles: Vec<JoinHandle<()>>,
    pub(super) h3_shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    /// HTTPS 是否实际启动成功（启动横幅展示用）
    pub(super) https_started: bool,
    /// HTTP/3 是否实际启动成功（启动横幅展示用）
    pub(super) http3_started: bool,
    /// TLS 证书来源描述（启动横幅展示用）
    pub(super) tls_source: Option<String>,
}

/// 启动 HTTPS / HTTP3、自动备份调度与数据库周期维护任务。
pub(super) async fn start_extra_servers(state: &AppState, config: &Config) -> Servers {
    let (mut handles, h3_shutdown, https_started, http3_started, tls_source) =
        start_https(state, config).await;
    if let Some(handle) = state.services.backup.spawn_scheduler() {
        handles.push(handle);
    }
    handles.push(repository::db::spawn_maintenance(state.pool.clone()));
    Servers {
        handles,
        h3_shutdown,
        https_started,
        http3_started,
        tls_source,
    }
}

/// 启动 HTTPS（TCP：HTTP/1.1 + HTTP/2）与 HTTP/3（UDP）。失败只记录警告，不影响原 HTTP 服务。
///
/// 返回 (后台任务句柄列表, HTTP/3 关闭信号发送端, HTTPS 是否启动, HTTP/3 是否启动, TLS 来源)；
/// HTTPS 端口为 0 时直接返回空。
async fn start_https(
    state: &AppState,
    config: &Config,
) -> (
    Vec<JoinHandle<()>>,
    Option<tokio::sync::oneshot::Sender<()>>,
    bool,
    bool,
    Option<String>,
) {
    let mut handles = Vec::new();
    if config.https_port == 0 {
        return (handles, None, false, false, None);
    }
    let tls_identity = match tls::load_or_generate(config) {
        Ok(identity) => identity,
        Err(err) => {
            tracing::warn!(error = %format!("{err:#}"), "TLS 证书准备失败，HTTPS / HTTP/3 未启动");
            return (handles, None, false, false, None);
        }
    };
    let tls_source = tls_identity.source.clone();
    tracing::debug!(source = %tls_source, "TLS 证书已加载");

    // HTTPS 路由比 HTTP 路由多两样：Alt-Svc 响应头（告诉浏览器同端口 UDP 提供 HTTP/3）
    // 和 HttpsRequest 扩展（中间件据此判定请求是直连 HTTPS，用于 HSTS 与真实 IP 解析）。
    let https_app = match router::build_https_router(state.clone(), config.https_port) {
        Ok(app) => app,
        Err(err) => {
            tracing::warn!(error = %format!("{err:#}"), "构造 HTTPS 路由失败");
            return (handles, None, false, false, Some(tls_source));
        }
    };
    // HTTP/3 用同一套路由，克隆一份给 QUIC 监听用
    let h3_app = https_app.clone();

    let rustls_config = match axum_server::tls_rustls::RustlsConfig::from_pem(
        tls_identity.cert_pem.clone().into_bytes(),
        tls_identity.key_pem.clone().into_bytes(),
    )
    .await
    {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!(error = %err, "加载 HTTPS TLS 配置失败");
            return (handles, None, false, false, Some(tls_source));
        }
    };

    let https_addr = config.https_bind_addr();
    let https_server = axum_server::bind_rustls(https_addr, rustls_config);
    let https_handle = tokio::spawn(async move {
        if let Err(err) = https_server
            .serve(https_app.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await
        {
            tracing::error!(error = %err, "HTTPS 服务异常退出");
        }
    });
    handles.push(https_handle);
    tracing::debug!(
        port = config.https_port,
        "HTTPS (HTTP/1.1 + HTTP/2) 已启动：https://127.0.0.1:{}/",
        config.https_port
    );

    let mut h3_shutdown = None;
    let mut http3_started = false;
    if config.http3_enabled {
        let (tx, rx) = tokio::sync::oneshot::channel();
        match http3::spawn(
            h3_app,
            https_addr,
            &tls_identity.cert_pem,
            &tls_identity.key_pem,
            rx,
        ) {
            Ok((local, handle)) => {
                h3_shutdown = Some(tx);
                handles.push(handle);
                http3_started = true;
                tracing::debug!(%local, port = config.https_port, "HTTP/3 (QUIC) 已启动，Alt-Svc 已开启");
            }
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "HTTP/3 启动失败，HTTPS 仍可用");
            }
        }
    }
    (handles, h3_shutdown, true, http3_started, Some(tls_source))
}

/// 对外提供 HTTP 服务，直到收到退出信号；返回退出原因。
///
/// `with_graceful_shutdown` 收到信号后停止接受新连接、等待进行中的请求结束；
/// 退出原因（正常退出 / Windows 控制台关闭）通过 oneshot 带回来给 `shutdown_gracefully`。
pub(super) async fn serve(
    app: axum::Router,
    listener: tokio::net::TcpListener,
) -> anyhow::Result<ShutdownKind> {
    let (shutdown_kind_tx, mut shutdown_kind_rx) = tokio::sync::oneshot::channel();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let kind = shutdown_signal().await;
        let _ = shutdown_kind_tx.send(kind);
    })
    .await?;
    Ok(shutdown_kind_rx
        .try_recv()
        .unwrap_or(ShutdownKind::Graceful))
}
