//! 缺失文件巡检：列出磁盘上找不到原件的媒体，以及「移除记录」（只删数据库和派生缓存）。

use super::TrashService;
use crate::error::AppError;
use crate::models::{MediaItem, MissingItem};

impl TrashService {
    /// 缺失文件列表（带 missing_at 时间戳）。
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
    /// 只能对打了缺失标记（missing_at）的媒体调用，防止误删正常媒体。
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
        // Live Photo 伴生视频跟着主照片一起移除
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
}
