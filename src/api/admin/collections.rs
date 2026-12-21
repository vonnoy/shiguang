//! 后台合集编辑与自动合集管理接口。

use axum::Json;
use axum::extract::{Path, State};
use chrono::Utc;

use crate::api::response::{ApiResponse, ApiResult};
use crate::models::{
    AdminAutoCollection, AdminCollectionDetail, FlagBody, UpdateCollectionRequest,
};
use crate::state::AppState;

pub(super) async fn admin_collection(
    State(state): State<AppState>,
    Path((dimension, value)): Path<(String, String)>,
) -> ApiResult<AdminCollectionDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::collections::admin_collection");
    Ok(ApiResponse::ok(
        state
            .services
            .collection
            .admin_detail(&dimension, &value)
            .await?,
    ))
}

pub(super) async fn update_collection(
    State(state): State<AppState>,
    Path((dimension, value)): Path<(String, String)>,
    Json(req): Json<UpdateCollectionRequest>,
) -> ApiResult<AdminCollectionDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::collections::update_collection");
    Ok(ApiResponse::ok(
        state
            .services
            .collection
            .update_meta(&dimension, &value, &req.description, &req.pinned_media_ids)
            .await?,
    ))
}
pub(super) async fn list_auto_collections(
    State(state): State<AppState>,
) -> ApiResult<Vec<AdminAutoCollection>> {
    let _timing_step = crate::timing::Step::new("api::admin::collections::list_auto_collections");
    Ok(ApiResponse::ok(
        state
            .services
            .auto_collection
            .admin_list(Utc::now().timestamp())
            .await?,
    ))
}

pub(super) async fn pin_auto_collection(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<FlagBody>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::collections::pin_auto_collection");
    state
        .services
        .auto_collection
        .set_pinned(id, body.value)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn ignore_auto_collection(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<FlagBody>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::collections::ignore_auto_collection");
    state
        .services
        .auto_collection
        .set_ignored(id, body.value)
        .await?;
    Ok(ApiResponse::ok(()))
}
