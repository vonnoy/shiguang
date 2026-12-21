//! 浏览者侧自动合集接口。
//! - GET /api/auto-collections       自动合集列表（同月同地点 / 事件簇；按设备排除隐藏媒体）
//! - GET /api/auto-collections/{id}  自动合集详情（全部媒体，新的在前）

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use chrono::Utc;

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::models::{AutoCollectionDetail, AutoCollectionSummary};
use crate::state::AppState;

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Vec<AutoCollectionSummary>> {
    let _timing_step = crate::timing::Step::new("api::auto_collections::list");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .auto_collection
            .list_for_viewer(viewer.as_deref(), Utc::now().timestamp())
            .await?,
    ))
}

pub async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<AutoCollectionDetail> {
    let _timing_step = crate::timing::Step::new("api::auto_collections::detail");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .auto_collection
            .detail(id, viewer.as_deref(), Utc::now().timestamp())
            .await?,
    ))
}
