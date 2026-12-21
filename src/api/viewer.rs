//! 浏览端访问口令（可选，public 模式配置 SHIGUANG_VIEWER_PASSWORD 后生效）。
//! - GET  /api/viewer/session  查看是否需要口令以及当前设备是否已通过
//! - POST /api/viewer/login    口令登录，成功后签发 HttpOnly Cookie 会话（12h）
//! - POST /api/viewer/logout   退出并清除 Cookie

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::response::{ApiResponse, ApiResult};
use crate::client_ip::ClientInfo;
use crate::error::AppError;
use crate::service::auth::{Role, clear_cookie, session_cookie};
use crate::state::AppState;

pub async fn session(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::viewer::session");
    let required = state.services.auth.viewer_required();
    let authenticated = !required || state.services.auth.is_authenticated(Role::Viewer, &headers);
    Ok(ApiResponse::ok(json!({
        "required": required,
        "authenticated": authenticated,
        "open": !required,
    })))
}

#[derive(Debug, Deserialize)]
pub struct PasswordBody {
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    Json(body): Json<PasswordBody>,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::viewer::login");
    if !state.services.auth.viewer_required() {
        return Ok(ApiResponse::ok(json!({ "ok": true })).into_response());
    }
    let client = client.map(|Extension(c)| c).unwrap_or_default();
    let token = state
        .services
        .auth
        .login_from(Role::Viewer, &body.password, client.ip)?;
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&session_cookie(Role::Viewer, &token, client.https)) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}

pub async fn logout(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    headers: HeaderMap,
) -> Response {
    let _timing_step = crate::timing::Step::new("api::viewer::logout");
    let https = client.map(|Extension(c)| c.https).unwrap_or(false);
    state.services.auth.logout(Role::Viewer, &headers);
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&clear_cookie(Role::Viewer, https)) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}
