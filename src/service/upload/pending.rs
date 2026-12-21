//! 重复内容命中信息、进程内待扫描哈希记录与秒传查询。

use super::{UploadService, UploadTarget};
use crate::error::AppError;
use crate::models::{MediaRow, UploadedFile};

/// 同一进程内刚上传、尚未被扫描入库的内容哈希（让连续上传可立即秒传）。
#[derive(Debug, Clone)]
pub(super) struct PendingHash {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) size: u64,
}

/// 重复内容命中的已有文件信息。
#[derive(Debug, Clone)]
pub struct DuplicateHit {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub media_id: Option<i64>,
}

impl DuplicateHit {
    pub fn into_uploaded(self, original: String, instant: bool) -> UploadedFile {
        UploadedFile {
            original,
            path: self.path,
            name: self.name,
            size: self.size,
            duplicate: true,
            instant,
            media_id: self.media_id,
        }
    }
}

fn row_to_hit(row: MediaRow) -> DuplicateHit {
    let name = row.path.rsplit('/').next().unwrap_or(&row.path).to_string();
    DuplicateHit {
        path: row.path,
        name,
        size: row.file_size as u64,
        media_id: Some(row.id),
    }
}

impl UploadService {
    /// 按内容哈希查已有媒体（先查数据库，再查本次进程内刚完成但尚未扫描的文件）。
    pub async fn find_duplicate(&self, hash: &str) -> Result<Option<DuplicateHit>, AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::pending::find_duplicate");
        if let Some(row) = self.media_repo.find_by_hash(hash).await? {
            return Ok(Some(row_to_hit(row)));
        }
        let pending = self
            .pending_hashes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(p) = pending.get(hash) {
            return Ok(Some(DuplicateHit {
                path: p.path.clone(),
                name: p.name.clone(),
                size: p.size,
                media_id: None,
            }));
        }
        Ok(None)
    }

    /// 记录刚落盘文件的内容哈希（秒传/重复检测用），并交给扫描器复用，避免入库时重复哈希。
    pub fn register_hash(&self, hash: &str, target: &UploadTarget, size: u64) {
        let mut pending = self
            .pending_hashes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if pending.len() > 10_000 {
            pending.clear();
        }
        pending.insert(
            hash.to_string(),
            PendingHash {
                path: target.rel_path.clone(),
                name: target.file_name.clone(),
                size,
            },
        );
        drop(pending);
        crate::service::hash::remember_known_hash(&self.known_hashes, &target.rel_path, size, hash);
    }
}
