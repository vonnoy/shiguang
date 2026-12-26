//! 备份与恢复相关的后台接口：列表 / 创建 / 删除 / 下载 / 暂存恢复 / 上传导入。
//!
//! 恢复与导入都是「暂存」语义：接口只把目标备份（或上传的文件）暂存到待恢复目录，
//! 真正替换数据库与配置发生在**下一次启动**、打开数据库之前（见 `bootstrap::lifecycle::apply_pending_backup`）。
//! 这样避免运行中替换正在使用的数据库文件。

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::BackupFileInfo;
use crate::state::AppState;

/// GET /api/admin/backups：按时间列出备份文件（data/backups/*.sgbackup）。
pub(crate) async fn list_backups(State(state): State<AppState>) -> ApiResult<Vec<BackupFileInfo>> {
    let _timing_step = crate::timing::Step::new("api::admin::data::list_backups");
    Ok(ApiResponse::ok(state.services.backup.list_backups().await?))
}

/// POST /api/admin/backups：立即创建一份备份（201 Created）。
pub(crate) async fn create_backup(State(state): State<AppState>) -> ApiResult<BackupFileInfo> {
    let _timing_step = crate::timing::Step::new("api::admin::data::create_backup");
    Ok(ApiResponse::created(
        state.services.backup.create_backup().await?,
    ))
}

/// DELETE /api/admin/backups/{name}：删除指定备份文件。
pub(crate) async fn delete_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::admin::data::delete_backup");
    state.services.backup.delete_backup(&name).await?;
    Ok(ApiResponse::ok(()))
}

/// POST /api/admin/backups/{name}/restore：暂存恢复请求，重启服务后生效。
pub(crate) async fn restore_backup(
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

/// GET /api/admin/backups/{name}/download：流式下载备份文件（不整块读进内存）。
/// 文件名通过 RFC 5987 的 `Content-Disposition` 带上 UTF-8 编码，兼容中文文件名。
pub(crate) async fn download_backup(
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

/// POST /api/admin/backups/import：导入客户端上传的备份文件（原始二进制请求体）。
///
/// 先流式写到 `data/backups/.import-<uuid>.upload` 临时文件（上限 8 GB），
/// 完整收完再交给 BackupService 校验并暂存——校验失败 / 中断都会删掉临时文件。
pub(crate) async fn import_backup(State(state): State<AppState>, body: Body) -> ApiResult<Value> {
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
                // 只取 DATA 帧；TRAILERS 等其它帧忽略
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
    // 先关文件再处理/删除（Windows 上打开句柄时无法删/改名）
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

/// RFC 5987 兼容的下载文件名头：ASCII 回退名 + UTF-8 百分号编码的 filename*。
/// 回退名把非 ASCII / 特殊字符替换成 `_`，保证老客户端也能拿到一个安全文件名。
pub(super) fn content_disposition(name: &str) -> String {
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
