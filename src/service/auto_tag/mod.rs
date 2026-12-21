//! 自动打标：GPS 地点标签、同天同地点事件标签、断点续跑与地点映射表。
//! 只写 source='auto' 的关联，不覆盖手动标签；不修改 reviewed 状态。
//!
//! 子模块：`places`（places.json 读写 + 距离/事件命名）、`cluster`（候选地点聚类）、
//! `job`（任务执行与事件标签同步）。

mod cluster;
mod job;
mod places;
#[cfg(test)]
mod tests;

pub use cluster::cluster_points;
pub(super) use places::display_path;
pub use places::{
    PLACES_FILE_NAME, event_label, haversine_m, load_places, nearest_place, places_path,
    save_places, validate_places,
};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;

use crate::config::Config;
use crate::models::{AutoTagOverview, AutoTagStatus, PlaceView};
use crate::repository::auto_tag::AutoTagRepository;
use crate::repository::collection::CollectionRepository;
use crate::repository::media::MediaRepository;
use crate::repository::tag::TagRepository;
use crate::service::auto_collection::AutoCollectionService;

/// 单张媒体的处理签名：文件 mtime + 大小 + 地点映射表指纹。
pub(super) fn media_sig(mtime: i64, file_size: i64, places_fp: &str) -> String {
    format!("{mtime}:{file_size}:{places_fp}")
}

/// 自动打标服务：GPS 地点/事件标签、断点续跑、候选地点与地点映射表。
pub struct AutoTagService {
    pub(super) config: Arc<Config>,
    pub(super) auto_tag_repo: AutoTagRepository,
    pub(super) collection_repo: CollectionRepository,
    pub(super) media_repo: MediaRepository,
    pub(super) tag_repo: TagRepository,
    pub(super) auto_collection_service: Arc<AutoCollectionService>,
    pub(super) status: Arc<Mutex<AutoTagStatus>>,
    /// 任务运行期间又收到运行请求时置位，结束后自动补跑一次
    pending: AtomicBool,
}

impl AutoTagService {
    pub fn new(
        config: Arc<Config>,
        auto_tag_repo: AutoTagRepository,
        collection_repo: CollectionRepository,
        media_repo: MediaRepository,
        tag_repo: TagRepository,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            config,
            auto_tag_repo,
            collection_repo,
            media_repo,
            tag_repo,
            auto_collection_service,
            status: Arc::new(Mutex::new(AutoTagStatus::default())),
            pending: AtomicBool::new(false),
        }
    }

    pub(super) fn lock_status(&self) -> std::sync::MutexGuard<'_, AutoTagStatus> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 整表保存地点映射表（校验 → 临时文件 → 原子 rename）。
    pub fn save_places(
        &self,
        raw: Vec<crate::models::Place>,
    ) -> anyhow::Result<Vec<crate::models::Place>> {
        let places = save_places(&self.config.data_dir, raw)?;
        tracing::info!(count = places.len(), "地点映射表已保存");
        Ok(places)
    }

    /// 任务状态快照。
    pub fn snapshot(&self) -> AutoTagStatus {
        self.lock_status().clone()
    }

    /// 后台展示：状态 + 实时读取的地点映射表（用户改了 places.json 不用重启）。
    pub fn overview(&self) -> AutoTagOverview {
        let status = self.snapshot();
        let (places, places_error) = match load_places(&self.config.data_dir) {
            Ok((p, _)) => (p.iter().map(PlaceView::from).collect(), None),
            Err(e) => (Vec::new(), Some(format!("{e:#}"))),
        };
        AutoTagOverview {
            status,
            places_file: display_path(&places_path(&self.config.data_dir)),
            places,
            places_error,
        }
    }

    /// 请求运行：空闲则立即启动（返回 true）；正在运行则标记结束后补跑一次（返回 false）。
    /// 多次请求会合并成一次补跑。
    pub fn request_run(self: &Arc<Self>, trigger: &'static str) -> bool {
        if self.try_start(trigger) {
            true
        } else {
            self.pending.store(true, Ordering::Release);
            false
        }
    }

    /// 如果当前没有自动打标任务在跑，就在后台启动一次。返回是否真的启动了。
    /// trigger: "manual"（后台按钮）或 "scan"（扫描完成自动衔接）。
    pub fn try_start(self: &Arc<Self>, trigger: &'static str) -> bool {
        {
            let mut st = self.lock_status();
            if st.running {
                return false;
            }
            *st = AutoTagStatus {
                running: true,
                trigger: Some(trigger.to_string()),
                started_at: Some(Utc::now().timestamp()),
                ..Default::default()
            };
        }

        tracing::info!(trigger, "自动打标开始");
        let service = Arc::clone(self);
        tokio::spawn(async move {
            let runner = Arc::clone(&service);
            let handle = tokio::spawn(async move { runner.run_job().await });
            let result = match handle.await {
                Ok(res) => res,
                Err(join_err) => Err(anyhow::anyhow!("自动打标任务异常终止：{join_err}")),
            };
            service.auto_collection_service.mark_dirty();
            {
                let mut st = service.lock_status();
                if let Err(err) = &result {
                    tracing::error!(error = %format!("{err:#}"), "自动打标失败");
                    st.last_error = Some(format!("{err:#}"));
                }
                st.running = false;
                st.current = None;
                st.finished_at = Some(Utc::now().timestamp());
                tracing::info!(
                    total = st.total,
                    processed = st.processed,
                    tagged = st.tagged,
                    events = st.events,
                    skipped = st.skipped,
                    failed = st.failed,
                    "自动打标结束"
                );
            }
            if service.pending.swap(false, Ordering::AcqRel) {
                tracing::info!("自动打标期间有新请求，补跑一次");
                service.try_start("pending");
            }
        });
        true
    }

    /// 扫描完成后调用：只有确实有媒体需要处理（GPS 未读 / 没打过标 / 文件或映射表变了）才自动启动。
    pub async fn start_if_pending(self: &Arc<Self>) {
        if self.snapshot().running {
            return;
        }
        let Ok((_, fp)) = load_places(&self.config.data_dir) else {
            tracing::warn!("自动打标跳过：places.json 解析失败");
            return;
        };
        let Ok(rows) = self.auto_tag_repo.list_media_states().await else {
            return;
        };
        let pending = rows.iter().any(|r| {
            let sig = media_sig(r.mtime, r.file_size, &fp);
            r.gps_checked == 0 || r.auto_sig.as_deref() != Some(sig.as_str())
        });
        if pending {
            self.try_start("scan");
        }
    }
}
