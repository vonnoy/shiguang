//! 回收站（软删）+ 缺失文件巡检 + Live Photo 配对的数据访问。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::MediaRow;
use crate::repository::media::COLUMNS;

// ---------- 回收站 ----------

// ---------- 缺失文件巡检 ----------

// ---------- 健康统计 ----------

// ---------- Live Photo 配对 ----------

#[derive(Clone)]
pub struct TrashRepository {
    pool: SqlitePool,
}

impl TrashRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 回收站列表（只列"主动删除"的行；Live Photo 伴生视频跟着主照片走，不单独列）。
    pub async fn list_trash(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::list_trash");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE deleted_at IS NOT NULL AND live_companion_of IS NULL \
             ORDER BY deleted_at DESC, id DESC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    /// 某个主媒体的伴生视频（不管是否在回收站，恢复/彻底删除时要一起处理）。
    pub async fn companions_of(&self, primary_id: i64) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::companions_of");
        let sql =
            format!("SELECT {COLUMNS} FROM media WHERE live_companion_of = ? ORDER BY id ASC");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(primary_id)
            .fetch_all(&self.pool)
            .await
    }

    /// 在一个事务里把多条媒体标成软删并记录原文件在回收站里的路径。
    /// items: (media_id, trash_path 相对 data_dir)
    pub async fn soft_delete_many(
        &self,
        items: &[(i64, Option<String>)],
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::trash::soft_delete_many");
        let mut tx = self.pool.begin().await?;
        for (id, trash_path) in items {
            sqlx::query(
                "UPDATE media SET deleted_at = ?, trash_path = ? WHERE id = ? AND deleted_at IS NULL",
            )
            .bind(now)
            .bind(trash_path)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// 恢复（清掉软删标记与回收站文件路径）。
    pub async fn restore_many(&self, ids: &[i64]) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::trash::restore_many");
        let mut tx = self.pool.begin().await?;
        for id in ids {
            sqlx::query(
                "UPDATE media SET deleted_at = NULL, trash_path = NULL WHERE id = ? AND deleted_at IS NOT NULL",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// 按 id 取回收站里的行（要求已软删）。
    pub async fn get_trashed(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::get_trashed");
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE id = ? AND deleted_at IS NOT NULL AND live_companion_of IS NULL"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 彻底删除数据库行（级联删除伴生视频、帖子关联、隐藏记录、标签关联），返回被删的主行。
    pub async fn purge_returning(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::purge_returning");
        let sql = format!(
            "DELETE FROM media WHERE id = ? AND deleted_at IS NOT NULL RETURNING {COLUMNS}"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 超期回收站条目（软删时间早于 cutoff 的主媒体行）。
    pub async fn expired_trash(&self, cutoff: i64) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::expired_trash");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE deleted_at IS NOT NULL AND deleted_at < ? AND live_companion_of IS NULL \
             ORDER BY deleted_at ASC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(cutoff)
            .fetch_all(&self.pool)
            .await
    }

    /// 彻底删除任意媒体行（缺失文件"移除记录"用，不要求 deleted_at）。返回被删主行。
    pub async fn hard_delete_returning(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::hard_delete_returning");
        let sql = format!("DELETE FROM media WHERE id = ? RETURNING {COLUMNS}");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn list_missing(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::list_missing");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE deleted_at IS NULL AND missing_at IS NOT NULL AND live_companion_of IS NULL \
             ORDER BY missing_at DESC, id DESC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    pub async fn count_missing(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::trash::count_missing");
        query_scalar(
            "SELECT COUNT(*) FROM media \
             WHERE deleted_at IS NULL AND missing_at IS NOT NULL AND live_companion_of IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_visible(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::trash::count_visible");
        query_scalar(
            "SELECT COUNT(*) FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_no_thumb(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::trash::count_no_thumb");
        query_scalar(
            "SELECT COUNT(*) FROM media \
             WHERE deleted_at IS NULL AND live_companion_of IS NULL AND thumb_path IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn count_trash(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::trash::count_trash");
        query_scalar(
            "SELECT COUNT(*) FROM media \
             WHERE deleted_at IS NOT NULL AND live_companion_of IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    /// 所有未删除、还没配对、不是伴生视频的视频行（配对扫描用）。
    pub async fn list_unpaired_videos(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::list_unpaired_videos");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE kind = 'video' AND live_companion_of IS NULL AND deleted_at IS NULL \
             ORDER BY id ASC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    /// 所有未删除的照片行（配对扫描用，按 path 查同名主干的视频）。
    pub async fn list_visible_photos(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::trash::list_visible_photos");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE kind = 'photo' AND live_companion_of IS NULL AND deleted_at IS NULL \
             ORDER BY id ASC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    pub async fn set_live_companion(&self, video_id: i64, photo_id: i64) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::trash::set_live_companion");
        sqlx::query("UPDATE media SET live_companion_of = ? WHERE id = ? AND kind = 'video'")
            .bind(photo_id)
            .bind(video_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 解除 Live Photo 伴生视频与主照片的配对（视频被删除 / 改名 / 移走后调用）。
    pub async fn clear_live_companion(&self, video_id: i64) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::trash::clear_live_companion");
        sqlx::query("UPDATE media SET live_companion_of = NULL WHERE id = ?")
            .bind(video_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
