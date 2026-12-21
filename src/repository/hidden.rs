//! 设备维度隐藏（hidden_media）的数据访问。

use sqlx::{SqlitePool, query_as, query_scalar};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct HiddenRow {
    pub viewer_id: String,
    pub media_id: i64,
    pub hidden_at: i64,
    pub reason: String,
}

#[derive(Clone)]
pub struct HiddenRepository {
    pool: SqlitePool,
}

impl HiddenRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 隐藏（或改原因）：同一设备同一张只保留最新一条。
    pub async fn hide(
        &self,
        viewer_id: &str,
        media_id: i64,
        reason: &str,
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::hidden::hide");
        sqlx::query(
            "INSERT INTO hidden_media (viewer_id, media_id, hidden_at, reason) VALUES (?, ?, ?, ?) \
             ON CONFLICT (viewer_id, media_id) DO UPDATE SET \
                hidden_at = excluded.hidden_at, reason = excluded.reason",
        )
        .bind(viewer_id)
        .bind(media_id)
        .bind(now)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 恢复显示（删掉这条隐藏记录）。返回是否真的删了一行。
    pub async fn restore(&self, viewer_id: &str, media_id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::hidden::restore");
        let res = sqlx::query("DELETE FROM hidden_media WHERE viewer_id = ? AND media_id = ?")
            .bind(viewer_id)
            .bind(media_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn is_hidden(&self, viewer_id: &str, media_id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::hidden::is_hidden");
        let n: i64 =
            query_scalar("SELECT COUNT(*) FROM hidden_media WHERE viewer_id = ? AND media_id = ?")
                .bind(viewer_id)
                .bind(media_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(n > 0)
    }

    /// 这台设备隐藏过的所有媒体 id（业务层做批量过滤用）。
    pub async fn list_hidden_ids(&self, viewer_id: &str) -> sqlx::Result<Vec<i64>> {
        let _timing_step = crate::timing::Step::new("repository::hidden::list_hidden_ids");
        query_scalar("SELECT media_id FROM hidden_media WHERE viewer_id = ?")
            .bind(viewer_id)
            .fetch_all(&self.pool)
            .await
    }

    /// 整理者后台：所有设备的隐藏记录，新的在前。
    pub async fn list_all(&self) -> sqlx::Result<Vec<HiddenRow>> {
        let _timing_step = crate::timing::Step::new("repository::hidden::list_all");
        query_as::<_, HiddenRow>(
            "SELECT viewer_id, media_id, hidden_at, reason FROM hidden_media \
             ORDER BY hidden_at DESC, media_id DESC",
        )
        .fetch_all(&self.pool)
        .await
    }
}
