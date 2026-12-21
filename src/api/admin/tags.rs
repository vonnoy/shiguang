//! 后台标签 / 待整理队列 / 批量打标接口。

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Deserialize;

use crate::api::response::{ApiResponse, ApiResult};
use crate::models::{
    BatchTagRequest, BatchTagResponse, CreateTagRequest, MergeTagsRequest, MergeTagsResponse,
    QueueDay, TagWithCount,
};
use crate::state::AppState;

pub(super) async fn list_tags(State(state): State<AppState>) -> ApiResult<Vec<TagWithCount>> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::list_tags");
    Ok(ApiResponse::ok(state.services.tag.list_tags().await?))
}

pub(super) async fn create_tag(
    State(state): State<AppState>,
    Json(req): Json<CreateTagRequest>,
) -> ApiResult<crate::models::TagBrief> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::create_tag");
    let (tag, created) = state
        .services
        .tag
        .create_tag(&req.dimension, &req.value)
        .await?;
    let code = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok(ApiResponse::with_status(code, tag))
}

pub(super) async fn delete_tag(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::delete_tag");
    state.services.tag.delete_tag(id).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn merge_tags(
    State(state): State<AppState>,
    Json(req): Json<MergeTagsRequest>,
) -> ApiResult<MergeTagsResponse> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::merge_tags");
    Ok(ApiResponse::ok(state.services.tag.merge_tags(req).await?))
}
#[derive(Debug, Deserialize)]
pub struct QueueQuery {
    /// 返回最近多少个"还有待整理媒体"的日子，默认 10，范围 1..=30
    pub days: Option<i64>,
}

pub(super) async fn queue(
    State(state): State<AppState>,
    Query(q): Query<QueueQuery>,
) -> ApiResult<Vec<QueueDay>> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::queue");
    Ok(ApiResponse::ok(
        state.services.tag.queue(q.days.unwrap_or(10)).await?,
    ))
}

pub(super) async fn batch_tag(
    State(state): State<AppState>,
    Json(req): Json<BatchTagRequest>,
) -> ApiResult<BatchTagResponse> {
    let _timing_step = crate::timing::Step::new("api::admin::tags::batch_tag");
    Ok(ApiResponse::ok(state.services.tag.batch_tag(req).await?))
}
