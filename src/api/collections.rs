//! 浏览者侧的合集接口（不需要口令，只读）：
//! - GET /api/collections                                  合集列表
//! - GET /api/collections/{dimension}/{value}              合集小专题：简介 + 封面 + 置顶 + 总数
//! - GET /api/collections/{dimension}/{value}/media        合集时间轴（游标分页，参数同 /api/media）

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use serde::Deserialize;

use crate::api::media::MediaListResponse;
use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::error::AppError;
use crate::models::{CollectionDetail, CollectionSummary, MediaItem};
use crate::service::media::DEFAULT_LIMIT;
use crate::state::AppState;

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Vec<CollectionSummary>> {
    let _timing_step = crate::timing::Step::new("api::collections::list");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .collection
            .list_summaries(viewer.as_deref())
            .await?,
    ))
}

pub async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((dimension, value)): Path<(String, String)>,
) -> ApiResult<CollectionDetail> {
    let _timing_step = crate::timing::Step::new("api::collections::detail");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .collection
            .detail(&dimension, &value, viewer.as_deref())
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub direction: Option<String>,
}

pub async fn media(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((dimension, value)): Path<(String, String)>,
    Query(q): Query<ListQuery>,
) -> ApiResult<MediaListResponse> {
    let _timing_step = crate::timing::Step::new("api::collections::media");
    let viewer = viewer_from_headers(&headers);
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT);
    let desc = match q.direction.as_deref() {
        None | Some("desc") => true,
        Some("asc") => false,
        Some(other) => {
            return Err(AppError::BadRequest(format!(
                "direction 只能是 desc 或 asc，收到 {other}"
            )));
        }
    };
    let (rows, next_cursor) = state
        .services
        .collection
        .list_media(
            &dimension,
            &value,
            q.cursor.as_deref(),
            limit,
            desc,
            viewer.as_deref(),
        )
        .await?;
    Ok(ApiResponse::ok(MediaListResponse {
        items: rows.into_iter().map(MediaItem::from).collect(),
        next_cursor,
    }))
}
