//! 上传口令会话：会话查询、登录、退出，以及 `require_upload` 中间件。
//!
//! 会话本身由 `AuthService` 维护（内存里的 token 表 + HttpOnly Cookie），
//! 这里只负责从 HTTP 请求里取口令 / Cookie、种下或清除 Cookie。

use axum::Json;
use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use crate::api::response::{ApiResponse, ApiResult};
use crate::client_ip::ClientInfo;
use crate::error::AppError;
use crate::models::UploadSessionStatus;
use crate::service::auth::{Role, clear_cookie, session_cookie};
use crate::state::AppState;

/// 上传接口鉴权中间件（挂在所有传文件的路由上）：
/// 1. 先做单 IP 请求频率限制（拿不到对端地址时跳过，如单元测试 oneshot）；
/// 2. 未配置上传口令（且后台口令也未配置）时直接放行；
/// 3. 否则要求有效上传会话——Cookie（登录后种下）或 `X-Upload-Password` 请求头都认。
pub(super) async fn require_upload(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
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

/// GET /api/upload/session：前端进入上传页时先查这个，决定要不要显示口令输入框。
pub(super) async fn session_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<UploadSessionStatus> {
    let _timing_step = crate::timing::Step::new("api::upload::session_status");
    let required = state.services.auth.upload_required();
    let authenticated = !required || state.services.auth.is_authenticated(Role::Upload, &headers);
    Ok(ApiResponse::ok(UploadSessionStatus {
        required,
        authenticated,
    }))
}

#[derive(Debug, Deserialize)]
pub(super) struct PasswordBody {
    password: String,
}

/// POST /api/upload/login：校验上传口令，成功后在响应头里种下 12 小时有效的会话 Cookie。
/// Secure 标记按请求是否 HTTPS（含可信代理转发的 X-Forwarded-Proto）决定。
pub(super) async fn login(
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

/// POST /api/upload/logout：清掉服务端会话，并用已过期的 Cookie 让浏览器删除本地凭据。
pub(super) async fn logout(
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
