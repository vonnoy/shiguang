//! 后台自动打标与地点映射表接口。

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use serde_json::{Value, json};

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{
    AutoTagOverview, ClearAutoTagsResponse, PlaceCandidate, PlaceView, SavePlacesRequest,
};
use crate::state::AppState;

pub(super) async fn auto_tag_status(State(state): State<AppState>) -> ApiResult<AutoTagOverview> {
    let _timing_step = crate::timing::Step::new("api::admin::auto_tag::auto_tag_status");
    Ok(ApiResponse::ok(state.services.auto_tag.overview()))
}

pub(super) async fn start_auto_tag(State(state): State<AppState>) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::auto_tag::start_auto_tag");
    let started = state.services.auto_tag.try_start("manual");
    let code = if started {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok(ApiResponse::with_status(
        code,
        json!({ "started": started }),
    ))
}

pub(super) async fn clear_auto_tags(
    State(state): State<AppState>,
) -> ApiResult<ClearAutoTagsResponse> {
    let _timing_step = crate::timing::Step::new("api::admin::auto_tag::clear_auto_tags");
    Ok(ApiResponse::ok(
        state.services.auto_tag.clear_auto_tags().await?,
    ))
}

pub(super) async fn place_candidates(
    State(state): State<AppState>,
) -> ApiResult<Vec<PlaceCandidate>> {
    let _timing_step = crate::timing::Step::new("api::admin::auto_tag::place_candidates");
    Ok(ApiResponse::ok(
        state.services.auto_tag.place_candidates().await?,
    ))
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export)]
pub(super) struct SavePlacesResponse {
    places: Vec<PlaceView>,
    auto_tag_started: bool,
}

pub(super) async fn save_places(
    State(state): State<AppState>,
    Json(req): Json<SavePlacesRequest>,
) -> ApiResult<SavePlacesResponse> {
    let _timing_step = crate::timing::Step::new("api::admin::auto_tag::save_places");
    let auto_tag = state.services.auto_tag.clone();
    let places = auto_tag
        .save_places(req.places)
        .map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    let views: Vec<PlaceView> = places.iter().map(PlaceView::from).collect();
    // 地点映射表变了：自动开始重新打标（如果当前有任务在跑，等它结束后再按新表补跑一次）
    let started = auto_tag.request_run("manual");
    Ok(ApiResponse::ok(SavePlacesResponse {
        places: views,
        auto_tag_started: started,
    }))
}
