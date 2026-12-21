//! 首页混合流接口。
//! - GET /api/feed?cursor=&limit=30&direction=desc|asc           媒体 + 帖子归并分页
//! - GET /api/feed?anchor_media_id={id}&limit=30                 从某张媒体开始往更旧的方向取（时间轴定位用）

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::error::AppError;
use crate::models::FeedItem;
use crate::service::post::FEED_DEFAULT_LIMIT;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct FeedQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub direction: Option<String>,
    /// 锚点：从这张媒体所在位置开始（只能和第一页一起用，不能和 cursor 同时给）
    pub anchor_media_id: Option<i64>,
    /// 时间点锚点（时间轴年/月跳转），从该 Unix 秒往更旧方向取一页
    pub anchor_ts: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct FeedResponse {
    pub items: Vec<FeedItem>,
    pub next_cursor: Option<String>,
}

pub async fn feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<FeedQuery>,
) -> ApiResult<FeedResponse> {
    let _timing_step = crate::timing::Step::new("api::feed::feed");
    let viewer = viewer_from_headers(&headers);
    let limit = q.limit.unwrap_or(FEED_DEFAULT_LIMIT);
    let desc = match q.direction.as_deref() {
        None | Some("desc") => true,
        Some("asc") => false,
        Some(other) => {
            return Err(AppError::BadRequest(format!(
                "direction 只能是 desc 或 asc，收到 {other}"
            )));
        }
    };
    let now = Utc::now().timestamp();
    let posts = &state.services.post;

    let (items, next_cursor) = if let Some(media_id) = q.anchor_media_id {
        if q.cursor.as_deref().is_some_and(|c| !c.is_empty()) {
            return Err(AppError::BadRequest(
                "anchor_media_id 只能用于第一页，不能和 cursor 同时传".to_string(),
            ));
        }
        posts
            .feed_from_media_anchor(media_id, limit, now, viewer.as_deref())
            .await?
    } else if let Some(ts) = q.anchor_ts {
        if q.cursor.as_deref().is_some_and(|c| !c.is_empty()) {
            return Err(AppError::BadRequest(
                "anchor_ts 只能用于第一页，不能和 cursor 同时传".to_string(),
            ));
        }
        posts
            .feed_from_ts_anchor(ts, limit, now, viewer.as_deref())
            .await?
    } else {
        posts
            .feed(q.cursor.as_deref(), limit, desc, now, viewer.as_deref())
            .await?
    };
    Ok(ApiResponse::ok(FeedResponse { items, next_cursor }))
}
