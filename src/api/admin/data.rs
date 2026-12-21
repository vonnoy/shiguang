//! 后台数据管理接口：隐藏记录、回收站、健康概览、重复/相似、缺失重定位与备份。

use axum::Json;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{
    BackupFileInfo, DuplicateGroup, HealthOverview, HiddenGroup, MissingItem, SimilarGroup,
    TrashItem,
};
use crate::state::AppState;

pub(super) async fn list_hidden(State(state): State<AppState>) -> ApiResult<Vec<HiddenGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_hidden");
    Ok(ApiResponse::ok(state.services.hidden.admin_list().await?))
}

pub(super) async fn restore_hidden(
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

pub(super) async fn delete_media(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::delete_media");
    // 改为移入回收站（软删，默认 30 天内可恢复）
    state.services.trash.admin_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn list_trash(State(state): State<AppState>) -> ApiResult<Vec<TrashItem>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_trash");
    Ok(ApiResponse::ok(state.services.trash.list_trash().await?))
}

pub(super) async fn restore_trash(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::restore_trash");
    state.services.trash.restore_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn purge_trash(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::purge_trash");
    state.services.trash.purge_trash(id).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn empty_trash(State(state): State<AppState>) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::empty_trash");
    let purged = state.services.trash.empty_trash().await?;
    Ok(ApiResponse::ok(json!({ "purged": purged })))
}

pub(super) async fn health(State(state): State<AppState>) -> ApiResult<HealthOverview> {
    let _timing_step = crate::timing::Step::new("api::admin::data::health");
    Ok(ApiResponse::ok(state.services.trash.health().await?))
}

pub(super) async fn list_duplicates(
    State(state): State<AppState>,
) -> ApiResult<Vec<DuplicateGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_duplicates");
    Ok(ApiResponse::ok(
        state.services.media.duplicate_groups().await?,
    ))
}

#[derive(Debug, Deserialize)]
pub(super) struct SimilarQuery {
    threshold: Option<u32>,
}

pub(super) async fn list_similar(
    State(state): State<AppState>,
    Query(q): Query<SimilarQuery>,
) -> ApiResult<Vec<SimilarGroup>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_similar");
    let threshold = q.threshold.unwrap_or(6).clamp(1, 20);
    Ok(ApiResponse::ok(
        state.services.similar.groups(threshold).await?,
    ))
}
#[derive(Debug, Deserialize)]
pub(super) struct BatchTrashBody {
    ids: Vec<i64>,
}

pub(super) async fn batch_trash(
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

/// 手动重新定位缺失文件：上传替换文件写回原路径，随后触发扫描刷新元数据。
pub(super) async fn relocate_missing(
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

pub(super) async fn list_backups(State(state): State<AppState>) -> ApiResult<Vec<BackupFileInfo>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_backups");
    Ok(ApiResponse::ok(state.services.backup.list_backups().await?))
}

pub(super) async fn create_backup(State(state): State<AppState>) -> ApiResult<BackupFileInfo> {
    let _timing_step = crate::timing::Step::new("api::admin::data::create_backup");
    Ok(ApiResponse::created(
        state.services.backup.create_backup().await?,
    ))
}

pub(super) async fn delete_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::delete_backup");
    state.services.backup.delete_backup(&name).await?;
    Ok(ApiResponse::ok(()))
}

pub(super) async fn restore_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::restore_backup");
    state
        .services
        .backup
        .stage_restore_from_backup(&name)
        .await?;
    Ok(ApiResponse::ok(json!({
        "staged": true,
        "message": "备份已暂存，请重启服务完成恢复",
    })))
}

pub(super) async fn download_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::admin::data::download_backup");
    let path = state.services.backup.backup_path(&name)?;
    let file = tokio::fs::File::open(&path).await?;
    let len = file.metadata().await?.len();
    let body = Body::from_stream(ReaderStream::with_capacity(file, 64 * 1024));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, len)
        .header(header::CONTENT_DISPOSITION, content_disposition(&name))
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .map_err(AppError::from)
}

/// 导入客户端上传的备份文件（原始二进制请求体），校验后暂存到待恢复目录。
pub(super) async fn import_backup(State(state): State<AppState>, body: Body) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::data::import_backup");
    const MAX_IMPORT_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    let backups = state.config.backups_dir();
    tokio::fs::create_dir_all(&backups).await?;
    let tmp = backups.join(format!(".import-{}.upload", uuid::Uuid::new_v4().simple()));
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut body = body;
    let mut total: u64 = 0;
    let mut fail: Option<AppError> = None;
    while let Some(frame) = body.frame().await {
        match frame {
            Ok(frame) => {
                if let Ok(data) = frame.into_data() {
                    total += data.len() as u64;
                    if total > MAX_IMPORT_BYTES {
                        fail = Some(AppError::BadRequest("备份文件过大".to_string()));
                        break;
                    }
                    if let Err(e) = file.write_all(&data).await {
                        fail = Some(AppError::Internal(anyhow::anyhow!("写入备份失败：{e}")));
                        break;
                    }
                }
            }
            Err(e) => {
                fail = Some(AppError::BadRequest(format!("读取备份上传失败：{e}")));
                break;
            }
        }
    }
    if let Err(e) = file.flush().await {
        fail.get_or_insert(AppError::Internal(anyhow::anyhow!("刷新备份失败：{e}")));
    }
    drop(file);
    if let Some(err) = fail {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(err);
    }
    let result = state.services.backup.stage_restore_from_path(&tmp).await;
    let _ = tokio::fs::remove_file(&tmp).await;
    result?;
    tracing::info!(bytes = total, "已导入备份并暂存，重启后生效");
    Ok(ApiResponse::ok(json!({
        "staged": true,
        "message": "备份已导入并暂存，请重启服务完成恢复",
    })))
}

pub(super) async fn list_missing(State(state): State<AppState>) -> ApiResult<Vec<MissingItem>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_missing");
    Ok(ApiResponse::ok(state.services.trash.list_missing().await?))
}

pub(super) async fn remove_missing(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::remove_missing");
    state.services.trash.remove_missing_record(id).await?;
    Ok(ApiResponse::ok(()))
}

/// RFC 5987 兼容的下载文件名头：ASCII 回退名 + UTF-8 百分号编码的 filename*。
fn content_disposition(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::content_disposition;

    #[test]
    fn content_disposition_escapes_non_ascii() {
        assert_eq!(
            content_disposition("backup-1.sgbackup"),
            "attachment; filename=\"backup-1.sgbackup\"; filename*=UTF-8''backup-1.sgbackup"
        );
        let s = content_disposition("备份\"x.sgbackup");
        assert!(s.contains("filename=\"___x.sgbackup\""));
        assert!(s.contains("%E5%A4%87"));
        assert!(!s.contains("\"备份"));
    }
}
