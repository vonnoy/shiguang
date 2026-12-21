//! 回看率相关浏览者接口：
//! - GET /api/archive     时间轴年/月归档计数（带 X-Viewer-Id 排除该设备隐藏）
//! - GET /api/search?q=   搜索合集 / 自动整理 / 帖子
//! - GET /api/tv/playlist?source=auto|on_this_day|featured|collections  TV 模式片单

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use chrono::Utc;
use serde::Deserialize;

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::models::{ArchiveYear, SearchResponse, TvPlaylist};
use crate::state::AppState;

pub async fn archive(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Vec<ArchiveYear>> {
    let _timing_step = crate::timing::Step::new("api::discover::archive");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state.services.media.archive(viewer.as_deref()).await?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

pub async fn search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> ApiResult<SearchResponse> {
    let _timing_step = crate::timing::Step::new("api::discover::search");
    let viewer = viewer_from_headers(&headers);
    let q = query.q.unwrap_or_default();
    Ok(ApiResponse::ok(
        state
            .services
            .search
            .search(&q, viewer.as_deref(), Utc::now().timestamp())
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct TvQuery {
    pub source: Option<String>,
}

pub async fn tv_playlist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TvQuery>,
) -> ApiResult<TvPlaylist> {
    let _timing_step = crate::timing::Step::new("api::discover::tv_playlist");
    let viewer = viewer_from_headers(&headers);
    let source = query.source.as_deref().unwrap_or("auto");
    Ok(ApiResponse::ok(
        state
            .services
            .tv
            .playlist(source, viewer.as_deref(), Utc::now().timestamp())
            .await?,
    ))
}
