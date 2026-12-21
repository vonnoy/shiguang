//! 自动打标的数据访问。
//!
//! - media_auto_tag：每张媒体的自动打标断点记录（文件签名 + 地点映射表指纹）
//! - media_tag 的 source 字段：自动写入的关联是 'auto'，整理者手动打的是 'manual'
//! - 同天同地点聚类查询（按 location 标签 × 本地拍摄日）

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::repository::tag::TagRow;

/// 自动打标需要读的媒体状态（带上次处理签名，NULL 表示还没处理过）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MediaAutoState {
    pub id: i64,
    pub path: String,
    pub kind: String,
    pub mtime: i64,
    pub file_size: i64,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub gps_checked: i64,
    pub auto_sig: Option<String>,
    pub auto_applied: Option<String>,
}

// ---------- 事件聚类：同一天 + 同一个地点标签 ----------

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LocationDayCluster {
    pub tag_id: i64,
    pub location: String,
    pub year: i64,
    pub md: String,
    pub count: i64,
}

/// 候选地点聚类用——所有带 GPS 的可见照片坐标。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct GpsPoint {
    pub id: i64,
    pub lat: f64,
    pub lon: f64,
    pub taken_at: i64,
}

#[derive(Clone)]
pub struct AutoTagRepository {
    pool: SqlitePool,
}

impl AutoTagRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn list_media_states(&self) -> sqlx::Result<Vec<MediaAutoState>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::list_media_states");
        query_as::<_, MediaAutoState>(
            "SELECT m.id AS id, m.path AS path, m.kind AS kind, m.mtime AS mtime, \
                    m.file_size AS file_size, m.gps_lat AS gps_lat, m.gps_lon AS gps_lon, \
                    m.gps_checked AS gps_checked, a.sig AS auto_sig, \
                    a.applied_json AS auto_applied \
             FROM media m LEFT JOIN media_auto_tag a ON a.media_id = m.id \
             WHERE m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY m.id ASC",
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn upsert_media_auto_tag(
        &self,
        media_id: i64,
        sig: &str,
        applied_json: &str,
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::upsert_media_auto_tag");
        sqlx::query(
            "INSERT INTO media_auto_tag (media_id, sig, processed_at, applied_json) \
             VALUES (?, ?, ?, ?) \
             ON CONFLICT (media_id) DO UPDATE SET \
                sig = excluded.sig, \
                processed_at = excluded.processed_at, \
                applied_json = excluded.applied_json",
        )
        .bind(media_id)
        .bind(sig)
        .bind(now)
        .bind(applied_json)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 加一条关联（已存在则忽略，不会把手动关联改成自动）。返回是否真的新增了一行。
    pub async fn insert_media_tag(
        &self,
        media_id: i64,
        tag_id: i64,
        source: &str,
    ) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::insert_media_tag");
        let res = sqlx::query(
            "INSERT OR IGNORE INTO media_tag (media_id, tag_id, source) VALUES (?, ?, ?)",
        )
        .bind(media_id)
        .bind(tag_id)
        .bind(source)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }

    /// 只删自动写入的关联（整理者手动打的同标签关联不动）。返回是否删了一行。
    pub async fn remove_auto_media_tag(&self, media_id: i64, tag_id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::remove_auto_media_tag");
        let res = sqlx::query(
            "DELETE FROM media_tag WHERE media_id = ? AND tag_id = ? AND source = 'auto'",
        )
        .bind(media_id)
        .bind(tag_id)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }

    /// 地点标签 × 本地拍摄年 × 本地拍摄日（MM-DD），媒体数 ≥ min_count 的簇。
    /// 地点标签可以是自动打上的（GPS 映射）也可以是整理者手动打的。
    pub async fn location_day_clusters(
        &self,
        min_count: i64,
    ) -> sqlx::Result<Vec<LocationDayCluster>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::location_day_clusters");
        query_as::<_, LocationDayCluster>(
            "SELECT t.id AS tag_id, t.value AS location, m.taken_local_year AS year, \
                    m.taken_local_md AS md, COUNT(*) AS count \
             FROM tag t \
             JOIN media_tag mt ON mt.tag_id = t.id \
             JOIN media m ON m.id = mt.media_id \
             WHERE t.dimension = 'location' \
               AND m.taken_local_year IS NOT NULL AND m.taken_local_md IS NOT NULL \
               AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             GROUP BY t.id, m.taken_local_year, m.taken_local_md \
             HAVING COUNT(*) >= ? \
             ORDER BY year DESC, md DESC, t.value ASC",
        )
        .bind(min_count)
        .fetch_all(&self.pool)
        .await
    }

    /// 某个地点标签在某年某天（MM-DD）拍下的媒体 id（新的在前）。
    pub async fn media_ids_for_location_day(
        &self,
        tag_id: i64,
        year: i64,
        md: &str,
    ) -> sqlx::Result<Vec<i64>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_tag::media_ids_for_location_day");
        query_scalar(
            "SELECT m.id FROM media m JOIN media_tag mt ON mt.media_id = m.id \
             WHERE mt.tag_id = ? AND m.taken_local_year = ? AND m.taken_local_md = ? \
               AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY m.taken_at DESC, m.id DESC",
        )
        .bind(tag_id)
        .bind(year)
        .bind(md)
        .fetch_all(&self.pool)
        .await
    }

    /// 某个标签下所有自动写入的关联媒体 id。
    pub async fn auto_linked_media_ids(&self, tag_id: i64) -> sqlx::Result<Vec<i64>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::auto_linked_media_ids");
        query_scalar("SELECT media_id FROM media_tag WHERE tag_id = ? AND source = 'auto'")
            .bind(tag_id)
            .fetch_all(&self.pool)
            .await
    }

    /// 清掉某个标签下所有自动写入的关联（手动关联保留）。
    pub async fn clear_auto_links(&self, tag_id: i64) -> sqlx::Result<u64> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::clear_auto_links");
        let res = sqlx::query("DELETE FROM media_tag WHERE tag_id = ? AND source = 'auto'")
            .bind(tag_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    /// 系统自动管理的标签（tag.auto = 1），按维度筛。
    pub async fn list_auto_tags(&self, dimension: &str) -> sqlx::Result<Vec<TagRow>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::list_auto_tags");
        query_as::<_, TagRow>(
            "SELECT id, dimension, value FROM tag WHERE dimension = ? AND auto = 1 ORDER BY id ASC",
        )
        .bind(dimension)
        .fetch_all(&self.pool)
        .await
    }

    /// 带自动关联（media_tag.source = 'auto'）的标签，按维度筛。
    /// 用于事件同步时把同名的手动事件标签也纳入"清理失效自动关联"的范围。
    pub async fn list_tags_with_auto_links(&self, dimension: &str) -> sqlx::Result<Vec<TagRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_tag::list_tags_with_auto_links");
        query_as::<_, TagRow>(
            "SELECT DISTINCT t.id AS id, t.dimension AS dimension, t.value AS value \
             FROM tag t JOIN media_tag mt ON mt.tag_id = t.id \
             WHERE t.dimension = ? AND mt.source = 'auto' \
             ORDER BY t.id ASC",
        )
        .bind(dimension)
        .fetch_all(&self.pool)
        .await
    }

    /// 没有任何媒体关联的自动标签（任务结束后清理用）。
    pub async fn list_empty_auto_tags(&self) -> sqlx::Result<Vec<TagRow>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::list_empty_auto_tags");
        query_as::<_, TagRow>(
            "SELECT t.id AS id, t.dimension AS dimension, t.value AS value FROM tag t \
             WHERE t.auto = 1 AND NOT EXISTS (SELECT 1 FROM media_tag mt WHERE mt.tag_id = t.id) \
             ORDER BY t.id ASC",
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn count_tag_links(&self, tag_id: i64) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::count_tag_links");
        query_scalar("SELECT COUNT(*) FROM media_tag WHERE tag_id = ?")
            .bind(tag_id)
            .fetch_one(&self.pool)
            .await
    }

    /// 清掉所有自动写入的媒体关联，返回删除行数。
    pub async fn clear_all_auto_links(&self) -> sqlx::Result<u64> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::clear_all_auto_links");
        let res = sqlx::query("DELETE FROM media_tag WHERE source = 'auto'")
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    /// 清空自动打标断点记录（下次运行会重新处理全部媒体），返回删除行数。
    pub async fn clear_media_auto_tag(&self) -> sqlx::Result<u64> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::clear_media_auto_tag");
        let res = sqlx::query("DELETE FROM media_auto_tag")
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected())
    }

    /// 还没被自动打标处理过的可见媒体数（没有断点记录 / 老数据没读过 GPS）。
    pub async fn count_unprocessed(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::count_unprocessed");
        query_scalar(
            "SELECT COUNT(*) FROM media m \
             LEFT JOIN media_auto_tag a ON a.media_id = m.id \
             WHERE m.deleted_at IS NULL AND m.live_companion_of IS NULL \
               AND (m.gps_checked = 0 OR a.media_id IS NULL)",
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn gps_points(&self) -> sqlx::Result<Vec<GpsPoint>> {
        let _timing_step = crate::timing::Step::new("repository::auto_tag::gps_points");
        query_as::<_, GpsPoint>(
            "SELECT id, gps_lat AS lat, gps_lon AS lon, taken_at FROM media \
             WHERE gps_lat IS NOT NULL AND gps_lon IS NOT NULL \
               AND deleted_at IS NULL AND live_companion_of IS NULL \
             ORDER BY taken_at DESC, id DESC",
        )
        .fetch_all(&self.pool)
        .await
    }
}
