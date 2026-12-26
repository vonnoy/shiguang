//! 小文件直传（`POST /api/upload/`）与秒传预检查（`POST /api/upload/check`）。
//!
//! 直传的 multipart 请求里字段顺序有意义：
//! - 可选 `path`：下一个文件的相对路径（保留文件夹结构上传时前端会先发它）；
//! - 可选 `hash`：下一个文件的 SHA-256（客户端预计算结果，服务端算完后比对）；
//! - `files` / `file`：文件内容本身（可在一个请求里出现多次）。
//!
//! 整个流程是**流式**的：一边从 multipart 读块，一边写 `.part` 临时文件 + 累计 SHA-256 +
//! 保留前 64 字节做魔数校验，不会把整个文件读进内存。

use axum::Json;
use axum::extract::{Multipart, State};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::normalize_hash;
use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{UploadCheckResponse, UploadErrorItem, UploadResponse, UploadedFile};
use crate::service::hash::hex_encode;
use crate::service::upload::{MAX_UPLOAD_BYTES, media_magic_ok};
use crate::state::AppState;

/// 单次 multipart 请求最多处理多少个文件字段（防止一个请求夹带无限文件）。
const MAX_FILES_PER_REQUEST: usize = 1000;

#[derive(Debug, Deserialize)]
pub(super) struct CheckBody {
    hash: String,
}

/// POST /api/upload/check：秒传预检查。内容哈希已存在则直接返回已有文件信息，客户端无需上传。
pub(super) async fn check_duplicate(
    State(state): State<AppState>,
    Json(body): Json<CheckBody>,
) -> ApiResult<UploadCheckResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::check_duplicate");
    let hash = normalize_hash(&body.hash)?;
    let hit = state.services.upload.find_duplicate(&hash).await?;
    Ok(ApiResponse::ok(match hit {
        Some(h) => UploadCheckResponse {
            exists: true,
            // instant = true：客户端据此显示「秒传」
            file: Some(h.into_uploaded(String::new(), true)),
        },
        None => UploadCheckResponse {
            exists: false,
            file: None,
        },
    }))
}

/// POST /api/upload/：单请求上传（前端「小文件直传」走这里）。
///
/// 单个文件的处理顺序：
/// 1. `create_partial` 在媒体目录创建 `.part` 临时文件（内置路径穿越 + 文件名规范化）；
/// 2. 流式读块 → 检查大小上限 → 写盘 + 累计哈希 + 采集头部 64 字节；
/// 3. 校验魔数（内容与扩展名是否相符）与客户端预计算哈希；
/// 4. flush 后关闭文件；失败则删掉 `.part` 并把该项记入 `errors`，继续处理下一个文件；
/// 5. 内容哈希命中已有媒体 → 删 `.part`、计为重复（秒传/复用），不重复占空间；
/// 6. 预占配额（RAII 守卫，失败自动释放）→ `finalize` 原子改名到正式路径 → 登记哈希供扫描复用。
///
/// 单个文件失败不影响同一请求里的其它文件：文件级错误放进 `errors` 数组返回，整体仍是 200。
pub(super) async fn upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<UploadResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::upload");
    let upload_service = &state.services.upload;
    // 并发槽位：同时处理的上传请求数受限，超出排队等待（信号量许可在函数结束时自动释放）
    let _slot = upload_service.acquire_slot().await?;
    upload_service.check_free_space()?;

    // 按字段顺序流式消费：path / hash 字段先记下来，留给紧跟其后的文件字段使用
    let mut pending_path: Option<String> = None;
    let mut pending_hash: Option<String> = None;
    let mut uploaded: Vec<UploadedFile> = Vec::new();
    let mut errors: Vec<UploadErrorItem> = Vec::new();
    let mut duplicates = 0usize;
    let mut new_files = 0usize;
    let mut file_fields = 0usize;

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                return Err(AppError::BadRequest(format!("上传数据格式不正确：{e}")));
            }
        };
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "path" {
            pending_path = field
                .text()
                .await
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            continue;
        }
        if field_name == "hash" {
            pending_hash = field
                .text()
                .await
                .ok()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            continue;
        }
        if field_name != "files" && field_name != "file" {
            continue;
        }
        file_fields += 1;
        if file_fields > MAX_FILES_PER_REQUEST {
            return Err(AppError::BadRequest(format!(
                "单次上传文件数过多（最多 {MAX_FILES_PER_REQUEST} 个）"
            )));
        }

        let original_name = field.file_name().unwrap_or("").to_string();
        let preferred = pending_path.take();
        let expected_hash = pending_hash.take();
        // 返回给前端的「原始文件名」：优先用相对路径（含文件夹），没有就用文件名
        let original = preferred.clone().unwrap_or_else(|| original_name.clone());
        let mut field = field;

        let (target, mut file) = match upload_service
            .create_partial(preferred.as_deref(), &original_name)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                // 把这一字段剩余数据读掉，再继续处理后面的文件（multipart 流必须消费完当前字段）
                while let Ok(Some(_)) = field.chunk().await {}
                let msg = match e {
                    AppError::BadRequest(m) => m,
                    other => other.to_string(),
                };
                errors.push(UploadErrorItem {
                    original,
                    error: msg,
                });
                continue;
            }
        };

        let mut size: u64 = 0;
        let mut head: Vec<u8> = Vec::with_capacity(64);
        let mut hasher = Sha256::new();
        let mut fail: Option<String> = None;
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    size += chunk.len() as u64;
                    if size > MAX_UPLOAD_BYTES {
                        fail = Some("文件超过大小上限（4 GB）".to_string());
                        break;
                    }
                    // 只保留前 64 字节：魔数校验只需要文件头
                    if head.len() < 64 {
                        let take = (64 - head.len()).min(chunk.len());
                        head.extend_from_slice(&chunk[..take]);
                    }
                    hasher.update(&chunk);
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
        // 魔数白名单：防止把任意内容改成 .jpg 伪装媒体（比如 HTML 当图片）
        if fail.is_none() && !media_magic_ok(&target.file_name, &head) {
            fail = Some("文件内容与扩展名不符".to_string());
        }
        let content_hash = if fail.is_none() {
            let h = hex_encode(&hasher.finalize());
            // 客户端预计算的哈希与服务端实算不一致：传输过程有损坏或被篡改
            if let Some(expected) = expected_hash.as_deref()
                && !expected.eq_ignore_ascii_case(&h)
            {
                fail = Some("文件内容校验失败（哈希不一致）".to_string());
            }
            Some(h)
        } else {
            None
        };
        if fail.is_none()
            && let Err(e) = file.flush().await
        {
            fail = Some(format!("写入文件失败：{e}"));
        }
        // 显式关闭文件句柄（Windows 下文件仍被打开时无法改名/删除）
        drop(file);

        if let Some(err) = fail {
            upload_service.discard_partial(&target).await;
            errors.push(UploadErrorItem {
                original,
                error: err,
            });
            continue;
        }

        // 重复内容：不再落盘，返回已有文件信息（提示重复并复用）
        let hash = content_hash.unwrap_or_default();
        if let Some(hit) = upload_service.find_duplicate(&hash).await? {
            upload_service.discard_partial(&target).await;
            duplicates += 1;
            tracing::info!(original = %original, hash = %hash, existing = %hit.path, "上传内容重复，复用已有文件");
            uploaded.push(hit.into_uploaded(original, false));
            continue;
        }
        // 预占配额：`QuotaReservation` 在 Drop 时把未提交的预留释放掉（失败 / 提前 return 都安全）
        let _quota_guard = match upload_service.reserve_quota(size).await {
            Ok(guard) => guard,
            Err(e) => {
                upload_service.discard_partial(&target).await;
                let msg = match e {
                    AppError::InsufficientStorage(m) => m,
                    other => other.to_string(),
                };
                errors.push(UploadErrorItem {
                    original,
                    error: msg,
                });
                continue;
            }
        };

        if let Err(e) = upload_service.finalize(&target).await {
            upload_service.discard_partial(&target).await;
            let msg = match e {
                AppError::BadRequest(m) => m,
                other => other.to_string(),
            };
            errors.push(UploadErrorItem {
                original,
                error: msg,
            });
            continue;
        }
        // 登记内容哈希：随后的扫描发现这个新文件时可直接复用，不用再算一遍 SHA-256
        upload_service.register_hash(&hash, &target, size);
        new_files += 1;
        tracing::info!(path = %target.rel_path, size, hash = %hash, "收到上传文件");
        uploaded.push(UploadedFile {
            original,
            path: target.rel_path,
            name: target.file_name,
            size,
            duplicate: false,
            instant: false,
            media_id: None,
        });
    }

    if !uploaded.is_empty() || !errors.is_empty() {
        tracing::info!(
            uploaded = uploaded.len(),
            duplicates,
            failed = errors.len(),
            "上传请求处理完成"
        );
    }
    if new_files > 0 {
        // 触发增量扫描（防抖合并：同一批多个请求只会扫一次）
        state.services.scanner.ensure_scan_soon();
    }
    Ok(ApiResponse::ok(UploadResponse {
        uploaded,
        errors,
        duplicates,
    }))
}
