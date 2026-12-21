//! 大文件分片上传：可持久化会话、断点续传、单片追加与完成校验。

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::files::ChunkComplete;
use super::paths::media_magic_ok;
use super::{CHUNK_SIZE, MAX_UPLOAD_BYTES, UploadService, UploadTarget};
use crate::error::AppError;
use crate::models::{ChunkInitResponse, UploadedFile};

/// 分片上传持久化会话（重启后仍可续传）。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChunkSession {
    id: String,
    fingerprint: String,
    rel_path: String,
    file_name: String,
    original_name: String,
    size: u64,
    hash: Option<String>,
    created_at: i64,
    updated_at: i64,
}

/// 检查临时文件 `[offset, offset + data.len())` 区间是否已写入与 `data` 完全相同的内容。
async fn part_region_matches(part: &std::path::Path, offset: u64, data: &[u8]) -> bool {
    let Ok(mut file) = tokio::fs::File::open(part).await else {
        return false;
    };
    if file.seek(std::io::SeekFrom::Start(offset)).await.is_err() {
        return false;
    }
    let mut existing = vec![0u8; data.len()];
    file.read_exact(&mut existing).await.is_ok() && existing == data
}

impl UploadService {
    async fn load_session(&self, id: &str) -> Option<ChunkSession> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::load_session");
        if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || id.len() > 64 {
            return None;
        }
        let path = self.sessions_dir().join(format!("{id}.json"));
        let raw = tokio::fs::read_to_string(path).await.ok()?;
        serde_json::from_str(&raw).ok()
    }

    async fn save_session(&self, session: &ChunkSession) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::save_session");
        let dir = self.sessions_dir();
        tokio::fs::create_dir_all(&dir).await?;
        let path = dir.join(format!("{}.json", session.id));
        let tmp = dir.join(format!(
            ".{}.{}.tmp",
            session.id,
            uuid::Uuid::new_v4().simple()
        ));
        let data = serde_json::to_vec(session)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("序列化上传会话失败：{e}")))?;
        tokio::fs::write(&tmp, data).await?;
        tokio::fs::rename(&tmp, &path).await?;
        Ok(())
    }

    async fn delete_session(&self, id: &str) {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::delete_session");
        let _ = tokio::fs::remove_file(self.sessions_dir().join(format!("{id}.json"))).await;
    }

    fn session_lock(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self.chunk_locks.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// 清理不再被任何请求持有的会话锁（避免 chunk_locks 随上传会话无限增长）。
    fn drop_session_lock(&self, id: &str) {
        let mut map = self.chunk_locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get(id)
            && Arc::strong_count(existing) == 1
        {
            map.remove(id);
        }
    }

    async fn find_resumable(
        &self,
        fingerprint: &str,
        size: u64,
        hash: Option<&str>,
    ) -> Option<ChunkSession> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::find_resumable");
        let dir = self.sessions_dir();
        let Ok(mut rd) = tokio::fs::read_dir(&dir).await else {
            return None;
        };
        let mut best: Option<ChunkSession> = None;
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".json") || name.starts_with('.') {
                continue;
            }
            let Ok(raw) = tokio::fs::read_to_string(entry.path()).await else {
                continue;
            };
            let Ok(session) = serde_json::from_str::<ChunkSession>(&raw) else {
                continue;
            };
            if session.fingerprint != fingerprint || session.size != size {
                continue;
            }
            if let (Some(a), Some(b)) = (session.hash.as_deref(), hash)
                && !a.eq_ignore_ascii_case(b)
            {
                continue;
            }
            let part = self.part_path_for_owned(&session.rel_path, &session.file_name);
            let current = tokio::fs::metadata(&part)
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            if current <= size
                && best
                    .as_ref()
                    .is_none_or(|b| session.updated_at > b.updated_at)
            {
                best = Some(session);
            }
        }
        best
    }

    /// 初始化分片上传：相同指纹且未完成的旧会话自动续传，返回已接收偏移。
    #[allow(clippy::too_many_arguments)]
    pub async fn init_chunk(
        &self,
        preferred: Option<&str>,
        original_name: &str,
        size: u64,
        fingerprint: &str,
        hash: Option<&str>,
    ) -> Result<ChunkInitResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::init_chunk");
        if size == 0 {
            return Err(AppError::BadRequest("空文件（0 字节）".to_string()));
        }
        if size > MAX_UPLOAD_BYTES {
            return Err(AppError::BadRequest("文件超过大小上限（4 GB）".to_string()));
        }
        let now = chrono::Utc::now().timestamp();
        if let Some(session) = self.find_resumable(fingerprint, size, hash).await {
            let part = self.part_path_for_owned(&session.rel_path, &session.file_name);
            let offset = tokio::fs::metadata(&part)
                .await
                .map(|m| m.len())
                .unwrap_or(0)
                .min(size);
            tracing::info!(upload_id = %session.id, offset, size, "恢复未完成的分片上传");
            return Ok(ChunkInitResponse {
                upload_id: session.id,
                offset,
                chunk_size: CHUNK_SIZE,
            });
        }
        let (target, file) = self.create_partial(preferred, original_name).await?;
        drop(file);
        let id = uuid::Uuid::new_v4().simple().to_string();
        let session = ChunkSession {
            id: id.clone(),
            fingerprint: fingerprint.to_string(),
            rel_path: target.rel_path.clone(),
            file_name: target.file_name.clone(),
            original_name: original_name.to_string(),
            size,
            hash: hash.map(|h| h.to_ascii_lowercase()),
            created_at: now,
            updated_at: now,
        };
        self.save_session(&session).await?;
        tracing::info!(upload_id = %id, size, original = %original_name, "初始化分片上传");
        Ok(ChunkInitResponse {
            upload_id: id,
            offset: 0,
            chunk_size: CHUNK_SIZE,
        })
    }

    /// 追加一片数据；必须从当前偏移连续写入，返回写入后的新偏移。
    ///
    /// 幂等处理：客户端超时后会重新 init 对齐偏移并重发当前片，而服务端可能已经把上一片写完。
    /// 若收到的偏移落在已写入区域内且内容完全一致，视为重复重传直接返回当前偏移；
    /// 其余不连续偏移返回 409 Conflict，客户端重新 init 获取最新偏移后即可继续续传。
    pub async fn append_chunk(&self, id: &str, offset: u64, data: &[u8]) -> Result<u64, AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::append_chunk");
        let lock = self.session_lock(id);
        let _guard = lock.lock().await;
        let Some(mut session) = self.load_session(id).await else {
            return Err(AppError::NotFound);
        };
        let part = self.part_path_for_owned(&session.rel_path, &session.file_name);
        let current = tokio::fs::metadata(&part)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if offset != current {
            let end = offset.saturating_add(data.len() as u64);
            if offset < current && end <= current && part_region_matches(&part, offset, data).await
            {
                tracing::debug!(
                    target: "shiguang::timing",
                    event = "upload.chunk.replay",
                    upload_id = %id,
                    offset,
                    bytes = data.len(),
                    current_offset = current,
                    request_id = %crate::timing::current_request_id(),
                    "duplicate chunk replay accepted"
                );
                return Ok(current);
            }
            return Err(AppError::Conflict(format!(
                "分片偏移不一致（当前 {current}，收到 {offset}）"
            )));
        }
        if current.saturating_add(data.len() as u64) > session.size {
            return Err(AppError::BadRequest(
                "分片数据超过声明的文件大小".to_string(),
            ));
        }
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part)
            .await?;
        file.write_all(data).await?;
        file.flush().await?;
        drop(file);
        let new_offset = current + data.len() as u64;
        session.updated_at = chrono::Utc::now().timestamp();
        self.save_session(&session).await?;
        Ok(new_offset)
    }

    /// 完成分片上传：校验大小/魔数/哈希、复用重复内容并原子落盘。
    pub async fn complete_chunk(&self, id: &str) -> Result<ChunkComplete, AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::complete_chunk");
        let result = self.complete_chunk_locked(id).await;
        self.drop_session_lock(id);
        result
    }

    async fn complete_chunk_locked(&self, id: &str) -> Result<ChunkComplete, AppError> {
        let _timing_step =
            crate::timing::Step::new("service::upload::chunk::complete_chunk_locked");
        let lock = self.session_lock(id);
        let _guard = lock.lock().await;
        let Some(session) = self.load_session(id).await else {
            return Err(AppError::NotFound);
        };
        let target = UploadTarget {
            rel_path: session.rel_path.clone(),
            abs_final: self.config.media_dir.join(&session.rel_path),
            part_path: self.part_path_for_owned(&session.rel_path, &session.file_name),
            file_name: session.file_name.clone(),
        };
        let len = tokio::fs::metadata(&target.part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if len != session.size {
            return Err(AppError::BadRequest(format!(
                "文件尚未传完（已接收 {len} / {} 字节）",
                session.size
            )));
        }
        let mut head = vec![0u8; 64];
        let n = {
            use tokio::io::AsyncReadExt;
            let mut f = tokio::fs::File::open(&target.part_path).await?;
            f.read(&mut head).await?
        };
        head.truncate(n);
        if !media_magic_ok(&target.file_name, &head) {
            self.discard_partial(&target).await;
            self.delete_session(id).await;
            return Err(AppError::BadRequest("文件内容与扩展名不符".to_string()));
        }
        let part_for_hash = target.part_path.clone();
        let content_hash =
            tokio::task::spawn_blocking(move || crate::service::hash::sha256_file(&part_for_hash))
                .await
                .map_err(|e| AppError::Internal(anyhow::anyhow!("哈希任务异常：{e}")))?
                .map_err(|e| AppError::Internal(anyhow::anyhow!("计算文件哈希失败：{e}")))?;
        if let Some(expected) = session.hash.as_deref()
            && !expected.eq_ignore_ascii_case(&content_hash)
        {
            self.discard_partial(&target).await;
            self.delete_session(id).await;
            return Err(AppError::BadRequest(
                "文件内容校验失败（哈希不一致）".to_string(),
            ));
        }
        let original = session.original_name.clone();
        if let Some(hit) = self.find_duplicate(&content_hash).await? {
            self.discard_partial(&target).await;
            self.delete_session(id).await;
            tracing::info!(original = %original, existing = %hit.path, "分片上传内容重复，复用已有文件");
            return Ok(ChunkComplete {
                uploaded: hit.into_uploaded(original, false),
                duplicate: true,
                new_file: false,
            });
        }
        // 配额不足时同样清理临时文件与会话，避免残留
        let _quota_guard = match self.reserve_quota(session.size).await {
            Ok(guard) => guard,
            Err(e) => {
                self.discard_partial(&target).await;
                self.delete_session(id).await;
                return Err(e);
            }
        };
        if let Err(e) = self.finalize(&target).await {
            self.discard_partial(&target).await;
            self.delete_session(id).await;
            return Err(e);
        }
        self.register_hash(&content_hash, &target, session.size);
        self.delete_session(id).await;
        tracing::info!(path = %target.rel_path, size = session.size, "分片上传完成");
        Ok(ChunkComplete {
            uploaded: UploadedFile {
                original,
                path: target.rel_path,
                name: target.file_name,
                size: session.size,
                duplicate: false,
                instant: false,
                media_id: None,
            },
            duplicate: false,
            new_file: true,
        })
    }

    /// 取消分片上传：删除临时文件与会话。
    pub async fn cancel_chunk(&self, id: &str) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::cancel_chunk");
        let result = self.cancel_chunk_locked(id).await;
        self.drop_session_lock(id);
        result
    }

    async fn cancel_chunk_locked(&self, id: &str) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::chunk::cancel_chunk_locked");
        let lock = self.session_lock(id);
        let _guard = lock.lock().await;
        let Some(session) = self.load_session(id).await else {
            return Err(AppError::NotFound);
        };
        let part = self.part_path_for_owned(&session.rel_path, &session.file_name);
        let _ = tokio::fs::remove_file(part).await;
        self.delete_session(id).await;
        tracing::info!(upload_id = id, "已取消分片上传");
        Ok(())
    }
}
