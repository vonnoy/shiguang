//! 媒体库健康检查与修复接口：
//! - 健康概览（`GET /api/admin/health`）
//! - 重复内容（SHA-256 完全相同，`GET /api/admin/duplicates`）
//! - 相似照片（dHash 感知哈希，`GET /api/admin/similar?threshold=N`）
//! - 缺失文件：列表 / 重新定位（上传替换文件写回原路径）/ 移除记录。

use axum::extract::{Multipart, Path, Query, State};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{DuplicateGroup, HealthOverview, MissingItem, SimilarGroup};
use crate::state::AppState;

/// GET /api/admin/health：后台数据页顶部统计条（总数 / 缺失 / 无缩略图 / 待打标 / 占用 / 磁盘剩余）。
pub(crate) async fn health(State(state): State<AppState>) -> ApiResult<HealthOverview> {
    let _timing_step = crate::timing::Step::new("api::admin::data::health");
    Ok(ApiResponse::ok(state.services.trash.health().await?))
}

/// GET /api/admin/duplicates：按内容哈希分组的完全重复文件。
pub(crate) async fn list_duplicates(
    State(state): State<AppState>,
) -> ApiResult<Vec<DuplicateGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_duplicates");
    Ok(ApiResponse::ok(
        state.services.media.duplicate_groups().await?,
    ))
}

#[derive(Debug, Deserialize)]
pub(crate) struct SimilarQuery {
    /// 汉明距离阈值（越小越严格），默认 6，限制在 1~20
    threshold: Option<u32>,
}

/// GET /api/admin/similar：感知哈希相近的照片分组。
pub(crate) async fn list_similar(
    State(state): State<AppState>,
    Query(q): Query<SimilarQuery>,
) -> ApiResult<Vec<SimilarGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_similar");
    let threshold = q.threshold.unwrap_or(6).clamp(1, 20);
    Ok(ApiResponse::ok(
        state.services.similar.groups(threshold).await?,
    ))
}

/// POST /api/admin/missing/{id}/relocate：手动重新定位缺失文件。
///
/// 做法：从 multipart 里流式接收替换文件，先写到同目录的 `.relocate.part` 临时文件
/// （边写边检查 4 GB 上限 + 魔数校验），成功后原子改名回原相对路径，再触发一次增量扫描刷新元数据。
/// 原路径先做合法性检查（不能是绝对路径 / 含 `..` / 反斜杠），防止写到媒体目录之外。
pub(crate) async fn relocate_missing(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    mut multipart: Multipart,
) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::relocate_missing");
    let row = state.services.media.get_any_visible(id).await?;
    let old_rel = row.path.clone();
    if old_rel.is_empty()
        || old_rel.starts_with('/')
        || old_rel.contains('\\')
        || old_rel.split('/').any(|s| s == "..")
    {
        return Err(AppError::BadRequest("原路径不合法".to_string()));
    }
    let abs = state.config.media_dir.join(&old_rel);
    if abs.is_file() {
        return Err(AppError::BadRequest(
            "原路径上文件已存在，直接重新扫描即可".to_string(),
        ));
    }
    let mut saved = false;
    let mut errors: Vec<String> = Vec::new();
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => return Err(AppError::BadRequest(format!("上传数据格式不正确：{e}"))),
        };
        let name = field.name().unwrap_or("").to_string();
        if name != "file" && name != "files" {
            continue;
        }
        let mut field = field;
        if let Some(parent) = abs.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let file_name = abs
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        // 临时文件名以 `.` 开头，扫描器的跳过规则会忽略隐藏文件，避免扫描到半截文件
        let part = abs.with_file_name(format!(".{file_name}.relocate.part"));
        let _ = tokio::fs::remove_file(&part).await;
        let mut file = tokio::fs::File::create(&part).await?;
        let mut size = 0u64;
        let mut head = Vec::with_capacity(64);
        let mut fail: Option<String> = None;
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    size += chunk.len() as u64;
                    if size > crate::service::upload::MAX_UPLOAD_BYTES {
                        fail = Some("文件超过大小上限（4 GB）".to_string());
                        break;
                    }
                    if head.len() < 64 {
                        let take = (64 - head.len()).min(chunk.len());
                        head.extend_from_slice(&chunk[..take]);
                    }
                    if let Err(e) = file.write_all(&chunk).await {
                        fail = Some(format!("写入文件失败：{e}"));
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    fail = Some(format!("接收上传数据失败：{e}"));
                    break;
                }
            }
        }
        // 魔数校验用原文件名（扩展名来自原路径）
        if fail.is_none() && !crate::service::upload::media_magic_ok(&file_name, &head) {
            fail = Some("文件内容与扩展名不符".to_string());
        }
        if fail.is_none()
            && let Err(e) = file.flush().await
        {
            fail = Some(format!("写入文件失败：{e}"));
        }
        drop(file);
        if let Some(err) = fail {
            let _ = tokio::fs::remove_file(&part).await;
            errors.push(err);
            continue;
        }
        tokio::fs::rename(&part, &abs).await?;
        saved = true;
        break;
    }
    if !saved {
        return Err(AppError::BadRequest(
            errors
                .first()
                .cloned()
                .unwrap_or_else(|| "没有收到替换文件".to_string()),
        ));
    }
    tracing::info!(media_id = id, path = %old_rel, "手动重新定位缺失媒体文件");
    state.services.scanner.ensure_scan_soon();
    Ok(ApiResponse::ok(json!({
        "relocated": true,
        "path": old_rel,
    })))
}

/// GET /api/admin/missing：缺失文件列表（库里还在、磁盘上找不到原件）。
pub(crate) async fn list_missing(State(state): State<AppState>) -> ApiResult<Vec<MissingItem>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_missing");
    Ok(ApiResponse::ok(state.services.trash.list_missing().await?))
}

/// DELETE /api/admin/missing/{id}：只移除数据库记录（不碰磁盘，文件本来就不在）。
pub(crate) async fn remove_missing(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::remove_missing");
    state.services.trash.remove_missing_record(id).await?;
    Ok(ApiResponse::ok(()))
}
