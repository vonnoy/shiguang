//! 后台帖子管理接口。

use axum::Json;
use axum::extract::{Path, State};
use chrono::Utc;

use crate::api::response::{ApiResponse, ApiResult};
use crate::models::{
    AddPostMediaRequest, AdminPostDetail, AdminPostSummary, CreatePostRequest, UpdatePostRequest,
};
use crate::state::AppState;

pub(super) async fn list_posts(State(state): State<AppState>) -> ApiResult<Vec<AdminPostSummary>> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::list_posts");
    Ok(ApiResponse::ok(state.services.post.admin_list().await?))
}

pub(super) async fn create_post(
    State(state): State<AppState>,
    Json(req): Json<CreatePostRequest>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::create_post");
    let detail = state
        .services
        .post
        .admin_create(req, Utc::now().timestamp())
        .await?;
    Ok(ApiResponse::created(detail))
}

pub(super) async fn get_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::get_post");
    Ok(ApiResponse::ok(state.services.post.admin_get(id).await?))
}

pub(super) async fn update_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<UpdatePostRequest>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::update_post");
    Ok(ApiResponse::ok(
        state
            .services
            .post
            .admin_update(id, req, Utc::now().timestamp())
            .await?,
    ))
}

pub(super) async fn delete_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::delete_post");
    state.services.post.admin_delete(id).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn add_post_media(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<AddPostMediaRequest>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::add_post_media");
    Ok(ApiResponse::ok(
        state
            .services
            .post
            .admin_add_media(id, req, Utc::now().timestamp())
            .await?,
    ))
}

pub(super) async fn publish_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::publish_post");
    Ok(ApiResponse::ok(
        state
            .services
            .post
            .admin_publish(id, Utc::now().timestamp())
            .await?,
    ))
}

pub(super) async fn unpublish_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<AdminPostDetail> {
    let _timing_step = crate::timing::Step::new("api::admin::posts::unpublish_post");
    Ok(ApiResponse::ok(
        state
            .services
            .post
            .admin_unpublish(id, Utc::now().timestamp())
            .await?,
    ))
}
