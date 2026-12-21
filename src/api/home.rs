//! 首页聚合接口：
//! - GET /api/home  一次返回："今天/最近"区块 + "那年今日"分组 + 新入库横幅数据

use axum::extract::State;
use axum::http::HeaderMap;

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::models::HomeOverview;
use crate::state::AppState;

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<HomeOverview> {
    let _timing_step = crate::timing::Step::new("api::home::overview");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state.services.home.overview(viewer.as_deref()).await?,
    ))
}
