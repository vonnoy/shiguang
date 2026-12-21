//! 浏览者侧帖子接口（只读、只返回已发布）。
//! - GET /api/posts/{id}  帖子详情（标题 + 正文 + 按顺序排列的媒体）；草稿返回 404

use axum::extract::{Path, State};
use axum::http::HeaderMap;

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::models::PostDetail;
use crate::state::AppState;

pub async fn detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<PostDetail> {
    let _timing_step = crate::timing::Step::new("api::posts::detail");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .post
            .viewer_detail(id, viewer.as_deref())
            .await?,
    ))
}
