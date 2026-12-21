//! 家庭互动接口：评论、表情回应、家庭片单（写接口统一挂按 IP 限流中间件）。

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use chrono::Utc;
use serde::Deserialize;

use crate::api::response::{ApiResponse, ApiResult};
use crate::api::viewer_from_headers;
use crate::error::AppError;
use crate::models::{FamilyComment, FamilyPick, InteractionSummary, PickToggleResponse};
use crate::state::AppState;

pub async fn summary(
    State(state): State<AppState>,
    Path((target_type, target_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> ApiResult<InteractionSummary> {
    let _timing_step = crate::timing::Step::new("api::interactions::summary");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state
            .services
            .interaction
            .summary(&target_type, target_id, viewer.as_deref())
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct AddCommentBody {
    #[serde(default)]
    pub author: String,
    pub body: String,
}

pub async fn add_comment(
    State(state): State<AppState>,
    Path((target_type, target_id)): Path<(String, i64)>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<AddCommentBody>,
) -> ApiResult<FamilyComment> {
    let _timing_step = crate::timing::Step::new("api::interactions::add_comment");
    let viewer = viewer_from_headers(&headers);
    let comment = state
        .services
        .interaction
        .add_comment(
            &target_type,
            target_id,
            &body.author,
            &body.body,
            Utc::now().timestamp(),
            viewer.as_deref(),
        )
        .await?;
    Ok(ApiResponse::created(comment))
}

#[derive(Debug, Deserialize)]
pub struct ReactionBody {
    pub emoji: String,
}

pub async fn toggle_reaction(
    State(state): State<AppState>,
    Path((target_type, target_id)): Path<(String, i64)>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<ReactionBody>,
) -> ApiResult<InteractionSummary> {
    let _timing_step = crate::timing::Step::new("api::interactions::toggle_reaction");
    let viewer = viewer_from_headers(&headers)
        .ok_or_else(|| AppError::BadRequest("缺少合法的设备标识".to_string()))?;
    Ok(ApiResponse::ok(
        state
            .services
            .interaction
            .toggle_reaction(
                &target_type,
                target_id,
                &body.emoji,
                &viewer,
                Utc::now().timestamp(),
            )
            .await?,
    ))
}

pub async fn list_picks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Vec<FamilyPick>> {
    let _timing_step = crate::timing::Step::new("api::interactions::list_picks");
    let viewer = viewer_from_headers(&headers);
    Ok(ApiResponse::ok(
        state.services.interaction.picks(viewer.as_deref()).await?,
    ))
}

pub async fn toggle_pick(
    State(state): State<AppState>,
    Path(media_id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<PickToggleResponse> {
    let _timing_step = crate::timing::Step::new("api::interactions::toggle_pick");
    let viewer = viewer_from_headers(&headers)
        .ok_or_else(|| AppError::BadRequest("缺少合法的设备标识".to_string()))?;
    Ok(ApiResponse::ok(
        state
            .services
            .interaction
            .toggle_pick(media_id, &viewer, Utc::now().timestamp())
            .await?,
    ))
}

/// GET /api/family/activity：家庭动态（最近评论 / 回应 / 片单），按设备过滤隐藏媒体。
pub async fn activity(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<crate::models::FamilyActivity> {
    let _timing_step = crate::timing::Step::new("api::interactions::activity");
    let viewer = crate::api::viewer_from_headers(&headers);
    let items = state
        .services
        .interaction
        .activity(viewer.as_deref(), 40)
        .await?;
    Ok(ApiResponse::ok(crate::models::FamilyActivity { items }))
}
