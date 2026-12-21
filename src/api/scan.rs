//! 扫描接口：
//! - GET  /api/scan   查看当前扫描进度
//! - POST /api/scan   手动触发一次扫描（配置了后台/上传口令时要求已认证）

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use serde::Serialize;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::service::auth::Role;
use crate::service::scanner::ScanStatus;
use crate::state::AppState;

pub async fn status(State(state): State<AppState>) -> ApiResult<ScanStatus> {
    let _timing_step = crate::timing::Step::new("api::scan::status");
    Ok(ApiResponse::ok(state.services.scanner.snapshot()))
}

#[derive(Debug, Serialize)]
pub struct TriggerResponse {
    /// 这次请求是否真的启动了新扫描（false = 已经有扫描在跑）
    pub started: bool,
    #[serde(flatten)]
    pub status: ScanStatus,
}

/// 触发扫描的权限：未配置任何口令时保持开放；配置了口令时要求后台或上传会话。
fn can_trigger_scan(state: &AppState, headers: &HeaderMap) -> bool {
    let auth = &state.services.auth;
    if !auth.admin_enabled() && !auth.upload_required() {
        return true;
    }
    auth.is_authenticated(Role::Admin, headers) || auth.is_authenticated(Role::Upload, headers)
}

pub async fn trigger(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<TriggerResponse> {
    let _timing_step = crate::timing::Step::new("api::scan::trigger");
    if !can_trigger_scan(&state, &headers) {
        return Err(AppError::Unauthorized(
            "触发扫描需要后台或上传口令".to_string(),
        ));
    }
    let scanner = &state.services.scanner;
    let started = scanner.try_start();
    let body = TriggerResponse {
        started,
        status: scanner.snapshot(),
    };
    let code = if started {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok(ApiResponse::with_status(code, body))
}
