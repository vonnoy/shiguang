//! 浏览者隐藏接口。
//! - POST /api/hide  { media_id, reason }，请求头必须带 X-Viewer-Id

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::HideRequest;
use crate::state::AppState;

pub async fn hide_media(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<HideRequest>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::hidden::hide_media");
    let viewer = headers
        .get("x-viewer-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::BadRequest("缺少 X-Viewer-Id 请求头".to_string()))?;
    state.services.hidden.hide(viewer, req).await?;
    Ok(ApiResponse::ok(()))
}

#[derive(Debug, serde::Deserialize)]
pub struct RestoreHideBody {
    pub media_id: i64,
}

/// POST /api/hide/restore：撤销本设备对某张媒体的隐藏（隐藏后「撤销」用）。
pub async fn restore_media(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RestoreHideBody>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::hidden::restore_media");
    let viewer = headers
        .get("x-viewer-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::BadRequest("缺少 X-Viewer-Id 请求头".to_string()))?;
    state.services.hidden.unhide(viewer, req.media_id).await?;
    Ok(ApiResponse::ok(()))
}
