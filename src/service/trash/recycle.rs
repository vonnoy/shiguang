//! 回收站生命周期：移入（软删）→ 列表 → 恢复 / 彻底删除 → 清空 → 超期自动清理。
//!
//! 一致性要点：
//! - 移入时原文件只是**移动**到 `data/trash/{id}_{原文件名}`，数据库记录标 `deleted_at` 与 `trash_path`；
//! - 恢复前先检查全部目标路径（原位置没被占用、回收站文件还在），检查通过才开始移动，避免恢复到一半失败；
//! - 彻底删除时先删数据库行、再删磁盘文件（数据库删除失败就不会误删原文件）；
//! - 每次变更后调用 `auto_collection_service.mark_dirty()`，让自动合集下次访问时重算。

use std::path::Path;
use std::sync::Arc;

use chrono::Utc;

use super::{TrashService, move_file, trash_days_left};
use crate::error::AppError;
use crate::models::{MediaItem, MediaRow, TrashItem};

impl TrashService {
    /// 把一个媒体行对应的原文件移到回收站目录，返回写入数据库的相对路径（`trash/{id}_{name}`）。
    /// 源文件本来就不在（缺失文件 / 已被手动删）时返回 `None`，记录照常进回收站（`has_file=false`）。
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
        // 文件名前加媒体 id：不同目录下的同名文件进回收站不会互相覆盖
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

    /// 批量移入回收站（忽略已不存在的 id）；遇到其它错误立即中止并返回。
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

    /// 后台「删除原文件」：改为移入回收站（软删，可恢复）。Live Photo 伴生视频（同一组）一起处理。
    pub async fn admin_trash(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::admin_trash");
        let row = self
            .media_repo
            .get_by_id(id)
            .await?
            .ok_or(AppError::NotFound)?;
        // Live Photo 的伴生视频跟着主照片一起进出回收站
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
                // 回收站文件可能被手动清理掉：前端据此提示「原文件不在回收站」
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

    /// 彻底删除回收站里的一条（文件 + 缩略图 + 代理缓存 + DB 行级联，含伴生视频）。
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

    /// 彻底删除指定的一条回收站媒体（必须在回收站里，否则 NotFound）。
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

    /// 清空回收站，返回彻底删除的条数（单条失败不影响其它条）。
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
    /// `tokio::time::interval` 的第一次 tick 立即返回，所以启动时会先清理一遍。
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
}
