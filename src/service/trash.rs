//! 回收站（软删，默认保留 30 天）、缺失文件巡检与数据健康概览。

use std::path::Path;
use std::sync::Arc;

use chrono::Utc;
use walkdir::WalkDir;

use crate::config::Config;
use crate::error::AppError;
use crate::models::{HealthOverview, MediaItem, MediaRow, MissingItem, TrashItem};
use crate::repository::auto_tag::AutoTagRepository;
use crate::repository::media::MediaRepository;
use crate::repository::trash::TrashRepository;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::auto_tag;
use crate::service::live::LiveService;
use crate::service::proxy::ProxyService;

/// 移动文件：先 rename，失败（例如跨盘）再 copy + 删源。
async fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    let _timing_step = crate::timing::Step::new("service::trash::move_file");
    if let Some(parent) = dst.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
    }
    if tokio::fs::rename(src, dst).await.is_ok() {
        return Ok(());
    }
    tokio::fs::copy(src, dst)
        .await
        .map_err(|e| format!("复制到 {} 失败：{e}", dst.display()))?;
    tokio::fs::remove_file(src)
        .await
        .map_err(|e| format!("删除原文件失败 {}：{e}", src.display()))?;
    Ok(())
}

fn trash_days_left(deleted_at: i64, trash_days: i64, now: i64) -> i64 {
    let expire_at = deleted_at + trash_days * 86400;
    let secs = expire_at - now;
    if secs <= 0 { 0 } else { (secs + 86399) / 86400 }
}

fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// 回收站与数据健康服务。
pub struct TrashService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    trash_repo: TrashRepository,
    auto_tag_repo: AutoTagRepository,
    proxy_service: Arc<ProxyService>,
    live_service: Arc<LiveService>,
    auto_collection_service: Arc<AutoCollectionService>,
}

impl TrashService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        trash_repo: TrashRepository,
        auto_tag_repo: AutoTagRepository,
        proxy_service: Arc<ProxyService>,
        live_service: Arc<LiveService>,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            config,
            media_repo,
            trash_repo,
            auto_tag_repo,
            proxy_service,
            live_service,
            auto_collection_service,
        }
    }

    async fn move_row_to_trash(&self, row: &MediaRow) -> Option<String> {
        let _timing_step = crate::timing::Step::new("service::trash::move_row_to_trash");
        let src = self.config.media_dir.join(&row.path);
        if !src.is_file() {
            return None; // 源文件本来就不在：记录照常进回收站（has_file=false）
        }
        let file_name = Path::new(&row.path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}.bin", row.id));
        let trash_name = format!("{}_{}", row.id, file_name);
        let dst = self.config.trash_dir().join(&trash_name);
        match move_file(&src, &dst).await {
            Ok(()) => Some(format!("trash/{trash_name}")),
            Err(e) => {
                tracing::warn!("移入回收站失败 {}：{e}", src.display());
                None
            }
        }
    }

    /// 后台"删除原文件"：改为移入回收站（软删，可恢复）。Live Photo 伴生视频一起处理。
    /// 批量移入回收站（忽略已不存在的 id）。
    pub async fn admin_trash_many(&self, ids: &[i64]) -> Result<usize, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::admin_trash_many");
        let mut moved = 0usize;
        for &id in ids {
            match self.admin_trash(id).await {
                Ok(()) => moved += 1,
                Err(AppError::NotFound) => continue,
                Err(err) => return Err(err),
            }
        }
        Ok(moved)
    }

    pub async fn admin_trash(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::admin_trash");
        let row = self
            .media_repo
            .get_by_id(id)
            .await?
            .ok_or(AppError::NotFound)?;
        let companions = self.trash_repo.companions_of(id).await?;
        let mut rows = vec![row];
        rows.extend(companions.into_iter().filter(|c| c.deleted_at.is_none()));

        let mut items: Vec<(i64, Option<String>)> = Vec::with_capacity(rows.len());
        for r in &rows {
            let trash_path = self.move_row_to_trash(r).await;
            items.push((r.id, trash_path));
        }
        self.trash_repo
            .soft_delete_many(&items, Utc::now().timestamp())
            .await?;
        self.auto_collection_service.mark_dirty();
        tracing::info!(media_id = id, count = items.len(), "媒体移入回收站");
        Ok(())
    }

    /// 回收站列表（剩余天数、文件是否还在）。
    pub async fn list_trash(&self) -> Result<Vec<TrashItem>, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::list_trash");
        let now = Utc::now().timestamp();
        let rows = self.trash_repo.list_trash().await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let has_file = row
                    .trash_path
                    .as_deref()
                    .map(|p| self.config.data_dir.join(p).is_file())
                    .unwrap_or(false);
                let deleted_at = row.deleted_at.unwrap_or(now);
                TrashItem {
                    path: row.path.clone(),
                    media: MediaItem::from(row),
                    deleted_at,
                    days_left: trash_days_left(deleted_at, self.config.trash_days, now),
                    has_file,
                }
            })
            .collect())
    }

    /// 从回收站恢复一条（连同 Live Photo 伴生视频）。原位置被占用 / 回收站文件丢失会报错。
    pub async fn restore_trash(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::restore_trash");
        let row = self
            .trash_repo
            .get_trashed(id)
            .await?
            .ok_or(AppError::NotFound)?;
        let mut rows = vec![row];
        rows.extend(self.trash_repo.companions_of(id).await?);

        // 先检查全部目标，避免恢复到一半失败
        let mut moves: Vec<(std::path::PathBuf, std::path::PathBuf)> = Vec::new();
        for r in &rows {
            let dst = self.config.media_dir.join(&r.path);
            if dst.exists() {
                return Err(AppError::BadRequest(format!(
                    "原位置已有同名文件，无法恢复：{}（请先把现有文件移走）",
                    r.path
                )));
            }
            if let Some(rel) = &r.trash_path {
                let src = self.config.data_dir.join(rel);
                if !src.is_file() {
                    return Err(AppError::BadRequest(format!(
                        "回收站里的原文件不见了，无法恢复：{}",
                        r.path
                    )));
                }
                moves.push((src, dst));
            }
        }
        for (src, dst) in &moves {
            move_file(src, dst)
                .await
                .map_err(|e| AppError::Internal(anyhow::anyhow!("{e}")))?;
        }
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        self.trash_repo.restore_many(&ids).await?;
        self.auto_collection_service.mark_dirty();
        tracing::info!(media_id = id, "从回收站恢复媒体");
        Ok(())
    }

    /// 彻底删除回收站里的一条（文件 + 缩略图 + 代理缓存 + DB 行级联），返回删除的媒体行。
    async fn purge_one(&self, row: &MediaRow) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::purge_one");
        let mut rows = vec![row.clone()];
        rows.extend(self.trash_repo.companions_of(row.id).await?);
        // 先删数据库行，再删磁盘文件：DB 删除失败时不会误删原文件
        self.trash_repo.purge_returning(row.id).await?;
        for r in &rows {
            if let Some(rel) = &r.trash_path {
                let p = self.config.data_dir.join(rel);
                if let Err(e) = tokio::fs::remove_file(&p).await
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!("删除回收站文件失败 {}：{e}", p.display());
                }
            }
            if let Some(thumb) = &r.thumb_path {
                let p = self.config.data_dir.join(thumb);
                let _ = tokio::fs::remove_file(&p).await;
            }
            self.proxy_service
                .remove_cached(r.proxy_path.as_deref())
                .await;
            self.live_service.remove_cached(r.id).await;
        }
        self.auto_collection_service.mark_dirty();
        Ok(())
    }

    pub async fn purge_trash(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::purge_trash");
        let row = self
            .trash_repo
            .get_trashed(id)
            .await?
            .ok_or(AppError::NotFound)?;
        self.purge_one(&row).await?;
        tracing::info!(media_id = id, path = %row.path, "彻底删除回收站媒体");
        Ok(())
    }

    /// 清空回收站，返回彻底删除的条数。
    pub async fn empty_trash(&self) -> Result<usize, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::empty_trash");
        let rows = self.trash_repo.list_trash().await?;
        let mut n = 0;
        for row in &rows {
            if self.purge_one(row).await.is_ok() {
                n += 1;
            }
        }
        tracing::info!(count = n, "清空回收站");
        Ok(n)
    }

    /// 清理超期回收站条目（保留天数来自 SHIGUANG_TRASH_DAYS，默认 30）。
    pub async fn purge_expired(&self) -> Result<usize, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::purge_expired");
        let cutoff = Utc::now().timestamp() - self.config.trash_days * 86400;
        let rows = self.trash_repo.expired_trash(cutoff).await?;
        let mut n = 0;
        for row in &rows {
            if self.purge_one(row).await.is_ok() {
                n += 1;
            }
        }
        if n > 0 {
            tracing::info!(count = n, "清理超期回收站媒体");
        }
        Ok(n)
    }

    /// 后台定时任务：启动时跑一次，之后每 6 小时清理一次超期回收站。
    pub fn spawn_trash_janitor(self: &Arc<Self>) {
        let service = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(6 * 3600));
            loop {
                interval.tick().await;
                if let Err(e) = service.purge_expired().await {
                    tracing::warn!("清理超期回收站失败：{e}");
                }
            }
        });
    }

    // ---------- 缺失文件巡检 ----------

    /// 缺失文件列表（带 missing_at）。
    pub async fn list_missing(&self) -> Result<Vec<MissingItem>, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::list_missing");
        let rows = self.trash_repo.list_missing().await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let missing_at = row.missing_at.unwrap_or(0);
                MissingItem {
                    path: row.path.clone(),
                    media: MediaItem::from(row),
                    missing_at,
                }
            })
            .collect())
    }

    /// 缺失文件「移除记录」：只删数据库行和缩略图/代理缓存，不动任何磁盘上的媒体文件。
    pub async fn remove_missing_record(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::remove_missing_record");
        let row = self
            .media_repo
            .get_by_id_visible(id)
            .await?
            .ok_or(AppError::NotFound)?;
        if row.missing_at.is_none() {
            return Err(AppError::BadRequest(
                "这条媒体没有缺失标记，不需要移除记录".to_string(),
            ));
        }
        let companions = self.trash_repo.companions_of(id).await?;
        for r in std::iter::once(&row).chain(companions.iter()) {
            if let Some(thumb) = &r.thumb_path {
                let _ = tokio::fs::remove_file(self.config.data_dir.join(thumb)).await;
            }
            self.proxy_service
                .remove_cached(r.proxy_path.as_deref())
                .await;
            self.live_service.remove_cached(r.id).await;
        }
        self.trash_repo.hard_delete_returning(id).await?;
        self.auto_collection_service.mark_dirty();
        tracing::info!(media_id = id, "移除缺失媒体记录");
        Ok(())
    }

    // ---------- 数据健康概览 ----------

    pub async fn health(&self) -> Result<HealthOverview, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::health");
        let total = self.trash_repo.count_visible().await?;
        let missing = self.trash_repo.count_missing().await?;
        let no_thumb = self.trash_repo.count_no_thumb().await?;
        let pending_auto_tag = self.auto_tag_repo.count_unprocessed().await?;
        let trash_count = self.trash_repo.count_trash().await?;
        let places_count = auto_tag::load_places(&self.config.data_dir)
            .map(|(p, _)| p.len())
            .unwrap_or(0);
        let data_dir = self.config.data_dir.clone();
        let backups_dir = self.config.backups_dir();
        let media_dir = self.config.media_dir.clone();
        let (
            data_dir_bytes,
            trash_bytes,
            proxies_bytes,
            backups_bytes,
            backups_count,
            disk_free_bytes,
        ) = tokio::task::spawn_blocking(move || {
            let count = std::fs::read_dir(&backups_dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.file_name().to_string_lossy().ends_with(".sgbackup"))
                        .count()
                })
                .unwrap_or(0);
            let free = crate::service::upload::free_space_bytes(&media_dir);
            (
                dir_size(&data_dir),
                dir_size(&data_dir.join("trash")),
                dir_size(&data_dir.join("proxies")),
                dir_size(&backups_dir),
                count,
                if free == u64::MAX { 0 } else { free },
            )
        })
        .await
        .unwrap_or((0, 0, 0, 0, 0, 0));
        Ok(HealthOverview {
            total,
            missing,
            no_thumb,
            pending_auto_tag,
            trash_count,
            data_dir_bytes,
            trash_bytes,
            proxies_bytes,
            proxy_max_bytes: self.config.proxy_max_bytes,
            backups_bytes,
            backups_count,
            disk_free_bytes,
            places_count,
            trash_days: self.config.trash_days,
            lan_urls: {
                let mut urls = Vec::new();
                if let Some(ip) = crate::tls::detect_lan_ip() {
                    urls.push(format!("http://{ip}:{}", self.config.port));
                    if self.config.https_port > 0 {
                        urls.push(format!("https://{ip}:{}", self.config.https_port));
                    }
                }
                urls
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::trash_days_left;

    #[test]
    fn days_left_rounds_up_and_clamps() {
        assert_eq!(trash_days_left(1000, 30, 1000), 30);
        assert_eq!(trash_days_left(1000, 30, 1000 + 29 * 86400), 1);
        assert_eq!(trash_days_left(1000, 30, 1000 + 30 * 86400), 0);
        assert_eq!(trash_days_left(1000, 30, 1000 + 40 * 86400), 0);
    }
}
