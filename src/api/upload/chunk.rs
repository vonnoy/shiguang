//! 大文件分片上传接口：`chunk/init` → 多次 `chunk/{id}` append → `chunk/{id}/complete`。
//!
//! 协议要点（详细状态机在 `service/upload/chunk.rs`）：
//! - `init` 带文件指纹 + 大小（+ 可选整体 SHA-256）；命中未完成的旧会话时返回已有进度，实现断点续传；
//! - `append` 用 `X-Chunk-Offset` 声明本片起始偏移；必须与已接收偏移连续，偏移冲突返回 409；
//!   同一片幂等重传会被接受（客户端超时重试不会出错）；
//! - `complete` 校验总大小 / 魔数 / SHA-256 / 重复 / 配额后落盘正式文件。

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, Path, State};
use axum::http::HeaderMap;
use serde::Deserialize;

use super::normalize_hash;
use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{ChunkInitResponse, ChunkProgressResponse, UploadResponse};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub(super) struct ChunkInitBody {
    name: String,
    #[serde(default)]
    path: Option<String>,
    size: u64,
    fingerprint: String,
    #[serde(default)]
    hash: Option<String>,
}

/// POST /api/upload/chunk/init：创建（或找回）一个分片上传会话。
pub(super) async fn chunk_init(
    State(state): State<AppState>,
    Json(body): Json<ChunkInitBody>,
) -> ApiResult<ChunkInitResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_init");
    state.services.upload.check_free_space()?;
    state.services.upload.check_quota(0).await?;
    let hash = match body.hash.as_deref() {
        Some(h) if !h.trim().is_empty() => Some(normalize_hash(h)?),
        _ => None,
    };
    let fingerprint = body.fingerprint.trim();
    if fingerprint.is_empty() || fingerprint.len() > 200 {
        return Err(AppError::BadRequest("缺少合法的文件指纹".to_string()));
    }
    let resp = state
        .services
        .upload
        .init_chunk(
            body.path.as_deref(),
            &body.name,
            body.size,
            fingerprint,
            hash.as_deref(),
        )
        .await?;
    Ok(ApiResponse::ok(resp))
}

/// POST /api/upload/chunk/{id}：追加一个分片（请求体就是原始字节）。
/// 偏移放在请求头 `X-Chunk-Offset`；返回写入后的新偏移，客户端据此接着传下一片。
pub(super) async fn chunk_append(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(request_started): Extension<crate::timing::RequestStarted>,
    body: Bytes,
) -> ApiResult<ChunkProgressResponse> {
    // 请求体已被完整接收：receive_ms 是网络传输耗时，process_ms 是落盘耗时；
    // 二者拆开后在日志里可以一眼区分「上行慢」还是「磁盘慢」。
    let receive_ms = request_started.elapsed_ms();
    let process_started = std::time::Instant::now();
    let _timing_step = crate::timing::Step::new("api::upload::chunk_append");
    let offset = headers
        .get("x-chunk-offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .ok_or_else(|| AppError::BadRequest("缺少合法的 X-Chunk-Offset".to_string()))?;
    let new_offset = state
        .services
        .upload
        .append_chunk(&id, offset, &body)
        .await?;
    tracing::debug!(
        target: "shiguang::timing",
        event = "upload.chunk.appended",
        request_id = %crate::timing::current_request_id(),
        upload_id = %id,
        offset,
        bytes = body.len(),
        new_offset,
        receive_ms,
        process_ms = crate::timing::to_millis(process_started.elapsed()),
        "upload chunk appended"
    );
    Ok(ApiResponse::ok(ChunkProgressResponse {
        offset: new_offset,
    }))
}

/// POST /api/upload/chunk/{id}/complete：校验并完成分片上传，返回与直传一致的 UploadResponse。
/// 真正落了新文件时触发一次防抖增量扫描。
pub(super) async fn chunk_complete(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<UploadResponse> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_complete");
    let done = state.services.upload.complete_chunk(&id).await?;
    if done.new_file {
        state.services.scanner.ensure_scan_soon();
    }
    Ok(ApiResponse::ok(UploadResponse {
        duplicates: usize::from(done.duplicate),
        uploaded: vec![done.uploaded],
        errors: Vec::new(),
    }))
}

/// DELETE /api/upload/chunk/{id}：用户主动取消，清理服务端分片会话与临时文件。
pub(super) async fn chunk_cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<()> {
    let _timing_step = crate::timing::Step::new("api::upload::chunk_cancel");
    state.services.upload.cancel_chunk(&id).await?;
    Ok(ApiResponse::ok(()))
}
