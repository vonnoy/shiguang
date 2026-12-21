//! 媒体目录扫描：断点续跑、跳过规则、Live Photo 配对与缺失巡检。
//! 同一时间只允许一个扫描任务；跳过规则同时被文件监听复用。
//!
//! 子模块：`paths`（路径/跳过规则）、`scan`（全量扫描与单文件入库）、`pairing`（Live Photo 配对与巡检）。

mod pairing;
mod paths;
mod scan;

pub use paths::{
    PHOTO_EXTS, VIDEO_EXTS, collect_media_files, is_frontend_project_dir, is_skipped_dir_name,
    is_skipped_media_relative_path, is_skipped_relative_in_media_dir, is_web_root, kind_for,
    relative_path,
};

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde::Serialize;

use crate::client::ffmpeg::FfmpegClient;
use crate::config::Config;
use crate::repository::media::MediaRepository;
use crate::repository::trash::TrashRepository;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::auto_tag::AutoTagService;
use crate::service::live::LiveService;
use crate::service::proxy::ProxyService;
use crate::service::thumbnail::ThumbnailService;

/// 扫描状态快照（`GET /api/scan` 返回给前端轮询显示进度）。
#[derive(Debug, Clone, Serialize, Default)]
pub struct ScanStatus {
    pub running: bool,
    pub total: usize,
    pub processed: usize,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    /// 当前正在处理的文件（相对媒体目录）
    pub current: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub last_error: Option<String>,
}

/// 媒体目录扫描服务：启动全量/增量扫描、断点续跑、Live Photo 配对、缺失文件巡检。
pub struct ScannerService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    trash_repo: TrashRepository,
    live_service: Arc<LiveService>,
    proxy_service: Arc<ProxyService>,
    thumbnail_service: Arc<ThumbnailService>,
    ffmpeg: Arc<FfmpegClient>,
    auto_tag_service: Arc<AutoTagService>,
    auto_collection_service: Arc<AutoCollectionService>,
    status: Arc<Mutex<ScanStatus>>,
    /// 扫描进行中又有新的扫描请求（上传/监听）时置位，当前扫描结束后自动补跑一次
    pending_scan: Arc<AtomicBool>,
    /// Live Photo 内容标识 UUID 缓存：(相对路径, mtime, 大小) → UUID 列表
    uuid_cache: Mutex<HashMap<(String, i64, i64), Vec<String>>>,
    /// 与上传服务共享的「已上传文件哈希」缓存：刚上传的文件入库时免去重复整读哈希
    known_hashes: crate::service::hash::KnownHashes,
}

impl ScannerService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        trash_repo: TrashRepository,
        live_service: Arc<LiveService>,
        proxy_service: Arc<ProxyService>,
        thumbnail_service: Arc<ThumbnailService>,
        ffmpeg: Arc<FfmpegClient>,
        auto_tag_service: Arc<AutoTagService>,
        auto_collection_service: Arc<AutoCollectionService>,
        known_hashes: crate::service::hash::KnownHashes,
    ) -> Self {
        Self {
            config,
            media_repo,
            trash_repo,
            live_service,
            proxy_service,
            thumbnail_service,
            ffmpeg,
            auto_tag_service,
            auto_collection_service,
            status: Arc::new(Mutex::new(ScanStatus::default())),
            pending_scan: Arc::new(AtomicBool::new(false)),
            uuid_cache: Mutex::new(HashMap::new()),
            known_hashes,
        }
    }

    pub fn snapshot(&self) -> ScanStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 如果当前没有扫描在跑，就在后台启动一次。返回是否真的启动了。
    pub fn try_start(self: &Arc<Self>) -> bool {
        {
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            if st.running {
                return false;
            }
            *st = ScanStatus {
                running: true,
                started_at: Some(Utc::now().timestamp()),
                ..Default::default()
            };
        }

        let service = Arc::clone(self);
        tokio::spawn(async move {
            // 内层 spawn 隔离 panic：任务 panic 时 JoinError 返回，状态仍会被复位
            let runner = Arc::clone(&service);
            let handle = tokio::spawn(async move { runner.run_scan().await });
            let result = match handle.await {
                Ok(res) => res,
                Err(join_err) => Err(anyhow::anyhow!("扫描任务异常终止：{join_err}")),
            };
            let scan_ok = result.is_ok();
            {
                let mut st = service.status.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(err) = &result {
                    tracing::error!(error = %format!("{err:#}"), "扫描失败");
                    st.last_error = Some(format!("{err:#}"));
                }
                st.running = false;
                st.current = None;
                st.finished_at = Some(Utc::now().timestamp());
                tracing::info!(
                    total = st.total,
                    added = st.added,
                    updated = st.updated,
                    skipped = st.skipped,
                    failed = st.failed,
                    "扫描结束"
                );
            }
            service.auto_collection_service.mark_dirty();
            if scan_ok {
                service.auto_tag_service.start_if_pending().await;
            }
            if service.pending_scan.swap(false, Ordering::AcqRel) {
                tracing::info!("扫描期间有新变化，补跑一次扫描");
                service.try_start();
            }
        });
        true
    }

    /// 请求尽快扫描：空闲则立即启动，正在扫描则标记待补扫（合并多次请求）。
    pub fn ensure_scan_soon(self: &Arc<Self>) {
        if !self.try_start() {
            self.pending_scan.store(true, Ordering::Release);
            tracing::debug!("扫描正在运行，已标记待补扫");
        }
    }
}
