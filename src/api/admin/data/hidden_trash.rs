//! 隐藏记录与回收站相关的后台接口。
//!
//! 「删除」在本项目里一律是软删除：媒体行标记 `deleted_at`、原文件移到 `data/trash/`，
//! 保留期内可以恢复；只有「彻底删除 / 清空回收站 / 过期清理」才真正删除原文件。

use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{HiddenGroup, TrashItem};
use crate::state::AppState;

/// GET /api/admin/hidden：按设备（viewer_id）分组的隐藏记录。
pub(crate) async fn list_hidden(State(state): State<AppState>) -> ApiResult<Vec<HiddenGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_hidden");
    Ok(ApiResponse::ok(state.services.hidden.admin_list().await?))
}

/// DELETE /api/admin/hidden/{viewer_id}/{media_id}：取消某台设备对某媒体的隐藏。
pub(crate) async fn restore_hidden(
    State(state): State<AppState>,
    Path((viewer_id, media_id)): Path<(String, i64)>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::restore_hidden");
    state
        .services
        .hidden
        .admin_restore(&viewer_id, media_id)
        .await?;
    Ok(ApiResponse::ok(()))
}

/// DELETE /api/admin/media/{id}：删除媒体——软删，移入回收站（默认 30 天内可恢复）。
pub(crate) async fn delete_media(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::delete_media");
    // 改为移入回收站（软删，默认 30 天内可恢复）
    state.services.trash.admin_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

/// GET /api/admin/trash：回收站列表（含剩余保留天数）。
pub(crate) async fn list_trash(State(state): State<AppState>) -> ApiResult<Vec<TrashItem>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_trash");
    Ok(ApiResponse::ok(state.services.trash.list_trash().await?))
}

/// POST /api/admin/trash/{id}/restore：从回收站恢复（文件移回媒体目录 + 清除软删标记）。
pub(crate) async fn restore_trash(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::restore_trash");
    state.services.trash.restore_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

/// DELETE /api/admin/trash/{id}：彻底删除单条（删文件 + 删记录，不可恢复）。
pub(crate) async fn purge_trash(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::purge_trash");
    state.services.trash.purge_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

/// DELETE /api/admin/trash：清空回收站，返回实际清理的条数。
pub(crate) async fn empty_trash(State(state): State<AppState>) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::empty_trash");
    let purged = state.services.trash.empty_trash().await?;
    Ok(ApiResponse::ok(json!({ "purged": purged })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct BatchTrashBody {
    ids: Vec<i64>,
}

/// POST /api/admin/media/trash：批量移入回收站（一次最多 500 条），返回成功移动的条数。
pub(crate) async fn batch_trash(
    State(state): State<AppState>,
    Json(body): Json<BatchTrashBody>,
) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::batch_trash");
    if body.ids.is_empty() || body.ids.len() > 500 {
        return Err(AppError::BadRequest(
            "ids 数量必须在 1~500 之间".to_string(),
        ));
    }
    let moved = state.services.trash.admin_trash_many(&body.ids).await?;
    Ok(ApiResponse::ok(json!({ "moved": moved })))
}
