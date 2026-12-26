//! 多端上传接口（/api/upload/*）。
//!
//! 三个子模块按「鉴权 → 直传 → 分片」分工：
//! - [`session`]：上传口令登录 / 退出 / 会话状态，以及挂在上传路由上的 `require_upload` 中间件（口令 + 单 IP 限流）；
//! - [`direct`]：秒传预检查 `POST /check` 与单请求完整上传 `POST /`（字段 `path` / `hash` / `files`|`file`）；
//! - [`chunk`]：大文件分片会话 `init / append / complete / cancel`。
//!
//! 口令规则：上传口令（SHIGUANG_UPLOAD_PASSWORD）未设置时回退后台口令，两者都未设置则上传保持开放（兼容旧部署）。

mod chunk;
mod direct;
mod session;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};

use crate::error::AppError;
use crate::service::upload::CHUNK_SIZE;
use crate::state::AppState;

/// 上传路由表。
///
/// 拆成两组：
/// - `public`：登录 / 退出 / 会话状态——未登录也要能访问，否则没法输口令；
/// - `protected`：真正传文件的接口，统一挂 [`session::require_upload`] 做限流 + 口令校验。
///
/// Body 上限按路由分别设置：小文件直传不限大小（内部按 4 GB 上限流式检查，不整块读入内存）；
/// 分片 append 限制为 2 个分片大小，防止有人用超大请求体打服务。
pub fn router(state: AppState) -> Router<AppState> {
    let public = Router::new()
        .route("/session", get(session::session_status))
        .route("/login", post(session::login))
        .route("/logout", post(session::logout));
    let protected = Router::new()
        .route("/", post(direct::upload).layer(DefaultBodyLimit::disable()))
        .route("/check", post(direct::check_duplicate))
        .route("/chunk/init", post(chunk::chunk_init))
        .route(
            "/chunk/{id}",
            post(chunk::chunk_append)
                .delete(chunk::chunk_cancel)
                .layer(DefaultBodyLimit::max((CHUNK_SIZE * 2) as usize)),
        )
        .route("/chunk/{id}/complete", post(chunk::chunk_complete))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            session::require_upload,
        ));
    public.merge(protected)
}

/// 校验并规范化客户端传来的 SHA-256：去首尾空白、转小写，必须是 64 位十六进制。
/// 直传（`hash` 字段校验）和分片（`chunk/init` 的 `hash`）共用。
pub(super) fn normalize_hash(raw: &str) -> Result<String, AppError> {
    let h = raw.trim().to_ascii_lowercase();
    if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest("哈希格式不正确".to_string()));
    }
    Ok(h)
}
