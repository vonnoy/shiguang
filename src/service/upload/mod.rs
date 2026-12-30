//! 多端上传落盘：校验相对路径与文件头，UUIDv7 命名，先写 .part 再原子改名。
//!
//! 子模块：`paths`（路径规整/魔数校验）、`files`（临时文件与清理）、`chunk`（分片续传）、
//! `pending`（重复内容与秒传哈希）。

mod chunk;
mod files;
mod paths;
mod pending;
#[cfg(test)]
mod tests;

pub use files::ChunkComplete;
pub use paths::{media_magic_ok, normalize_rel_path};
pub use pending::DuplicateHit;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sg_singleflight::KeyedLock;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::config::Config;
use crate::error::AppError;
use crate::repository::media::MediaRepository;

/// 单文件大小上限：4 GB
pub const MAX_UPLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// 分片上传每片大小（4 MB）：更小的分片让慢速 / 相册导出场景的进度更平滑、重传代价更低。
pub const CHUNK_SIZE: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct UploadTarget {
    /// 相对媒体目录的最终路径（统一 / 分隔）
    pub rel_path: String,
    pub abs_final: PathBuf,
    pub part_path: PathBuf,
    pub file_name: String,
}

#[derive(Default)]
struct RateWindow {
    start: Option<Instant>,
    count: u32,
}

/// 配额预留凭证：drop 时释放预留字节，保证并发上传同时检查配额时不会超卖。
pub struct QuotaReservation<'a> {
    service: &'a UploadService,
    bytes: u64,
}

impl Drop for QuotaReservation<'_> {
    fn drop(&mut self) {
        if self.bytes == 0 {
            return;
        }
        let mut reserved = self
            .service
            .quota_reserved
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *reserved = reserved.saturating_sub(self.bytes);
    }
}

/// 上传服务：创建 .part 临时文件、完成后原子改名、失败清理、并发限制、分片续传与秒传查询。
pub struct UploadService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    semaphore: Arc<Semaphore>,
    pending_hashes: Mutex<HashMap<String, pending::PendingHash>>,
    /// 分片会话锁：同一会话的 append / complete / cancel 串行，guard drop 后自动清理空条目
    chunk_locks: KeyedLock<String>,
    rate: Mutex<HashMap<IpAddr, RateWindow>>,
    /// 正在落盘中的预留字节（配额检查先占位，避免并发超限）
    quota_reserved: Mutex<u64>,
    /// 与扫描服务共享的「已上传文件哈希」缓存：扫描入库时免去重复整读文件
    known_hashes: crate::service::hash::KnownHashes,
}

impl UploadService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        known_hashes: crate::service::hash::KnownHashes,
    ) -> Self {
        let limit = config.upload_max_concurrency.max(1);
        Self {
            config,
            media_repo,
            semaphore: Arc::new(Semaphore::new(limit)),
            pending_hashes: Mutex::new(HashMap::new()),
            chunk_locks: KeyedLock::new(),
            rate: Mutex::new(HashMap::new()),
            quota_reserved: Mutex::new(0),
            known_hashes,
        }
    }

    /// 单 IP 上传接口限流（每分钟请求数；未拿到对端地址时跳过）。
    pub fn check_rate(&self, ip: Option<IpAddr>) -> Result<(), AppError> {
        let limit = self.config.upload_rate_per_min;
        let Some(ip) = ip else { return Ok(()) };
        if limit == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let mut map = self.rate.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 10_000 && !map.contains_key(&ip) {
            // 先清理窗口已过期的记录，避免无差别清空把活跃 IP 的计数也重置
            map.retain(|_, e| {
                e.start
                    .is_some_and(|s| now.duration_since(s) < Duration::from_secs(60))
            });
            if map.len() > 10_000 {
                map.clear();
            }
        }
        let entry = map.entry(ip).or_default();
        let expired = entry
            .start
            .is_none_or(|s| now.duration_since(s) >= Duration::from_secs(60));
        if expired {
            entry.start = Some(now);
            entry.count = 0;
        }
        entry.count = entry.count.saturating_add(1);
        if entry.count > limit {
            return Err(AppError::TooManyRequests(
                "上传请求过于频繁，请稍后再试".to_string(),
            ));
        }
        Ok(())
    }

    /// 预留容量配额（SHIGUANG_STORAGE_QUOTA_GB，0=不限）。返回值 drop 时自动释放预留。
    pub async fn reserve_quota(&self, additional: u64) -> Result<QuotaReservation<'_>, AppError> {
        let quota = self.config.storage_quota_bytes;
        if quota == 0 {
            return Ok(QuotaReservation {
                service: self,
                bytes: 0,
            });
        }
        let current = self.media_repo.total_file_size().await?.max(0) as u64;
        let mut reserved = self
            .quota_reserved
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let used = current.saturating_add(*reserved);
        if used.saturating_add(additional) > quota {
            return Err(AppError::InsufficientStorage(format!(
                "媒体库容量配额不足（已用 {} MB，配额 {} MB）",
                used / (1024 * 1024),
                quota / (1024 * 1024)
            )));
        }
        *reserved = reserved.saturating_add(additional);
        Ok(QuotaReservation {
            service: self,
            bytes: additional,
        })
    }

    /// 媒体库总容量配额检查（SHIGUANG_STORAGE_QUOTA_GB，0=不限）。
    pub async fn check_quota(&self, additional: u64) -> Result<(), AppError> {
        let _guard = self.reserve_quota(additional).await?;
        Ok(())
    }

    /// 限制同时处理的上传请求数（超出排队）。
    pub async fn acquire_slot(&self) -> Result<OwnedSemaphorePermit, AppError> {
        self.semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| AppError::Internal(anyhow::anyhow!("上传队列已关闭")))
    }

    /// 检查数据盘可用空间；不足时拒绝上传。
    pub fn check_free_space(&self) -> Result<(), AppError> {
        if self.config.min_free_bytes == 0 {
            return Ok(());
        }
        let free = free_space_bytes(&self.config.media_dir);
        if free != u64::MAX && free < self.config.min_free_bytes {
            return Err(AppError::InsufficientStorage(format!(
                "磁盘剩余空间不足（剩余约 {} MB，至少保留 {} MB）",
                free / (1024 * 1024),
                self.config.min_free_bytes / (1024 * 1024)
            )));
        }
        Ok(())
    }

    pub(super) fn sessions_dir(&self) -> PathBuf {
        self.config.data_dir.join("upload-sessions")
    }
}

/// 磁盘可用字节数；Windows 用 GetDiskFreeSpaceExW，Unix 用 `df -Pk` 解析可用块数。
#[cfg(windows)]
pub fn free_space_bytes(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available: u64 = 0;
    // SAFETY: wide 以 NUL 结尾且存活到调用结束；其余输出指针可传 null。
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 { available } else { 0 }
}

/// Unix：`df -Pk <path>` 的第四列是可用 1024 字节块；失败返回 u64::MAX（跳过检查）。
#[cfg(unix)]
pub fn free_space_bytes(path: &Path) -> u64 {
    let output = std::process::Command::new("df")
        .arg("-Pk")
        .arg(path)
        .output()
        .ok();
    let Some(output) = output else {
        return u64::MAX;
    };
    if !output.status.success() {
        return u64::MAX;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                parts[3]
                    .parse::<u64>()
                    .ok()
                    .map(|kb| kb.saturating_mul(1024))
            } else {
                None
            }
        })
        .last()
        .unwrap_or(u64::MAX)
}

#[cfg(not(any(windows, unix)))]
pub fn free_space_bytes(_path: &Path) -> u64 {
    u64::MAX
}
