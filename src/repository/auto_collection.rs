//! 自动合集（auto_collection）的数据访问 + 聚类用的查询。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::MediaRow;
use crate::repository::media::COLUMNS as MEDIA_COLUMNS;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AutoCollectionRow {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub description: String,
    pub media_ids_json: String,
    pub pinned: i64,
    pub ignored: i64,
    pub updated_at: i64,
}

const COLUMNS: &str = "id, kind, label, description, media_ids_json, pinned, ignored, updated_at";

// ---------- 聚类候选查询 ----------

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LocationMonthCluster {
    pub tag_id: i64,
    pub location: String,
    pub year: i64,
    pub month: String,
    pub count: i64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventCluster {
    pub tag_id: i64,
    pub event: String,
    pub count: i64,
}

#[derive(Clone)]
pub struct AutoCollectionRepository {
    pool: SqlitePool,
}

impl AutoCollectionRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn list_all(&self) -> sqlx::Result<Vec<AutoCollectionRow>> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::list_all");
        let sql = format!(
            "SELECT {COLUMNS} FROM auto_collection ORDER BY pinned DESC, kind ASC, label ASC"
        );
        query_as::<_, AutoCollectionRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    pub async fn get(&self, id: i64) -> sqlx::Result<Option<AutoCollectionRow>> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::get");
        let sql = format!("SELECT {COLUMNS} FROM auto_collection WHERE id = ?");
        query_as::<_, AutoCollectionRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 插入或刷新一个自动合集（保留 pinned / ignored 标志）。
    /// 只有内容真的变了才写库，所以浏览者每次刷新首页时顺手重算也不会产生无谓写入。
    pub async fn upsert(
        &self,
        kind: &str,
        label: &str,
        description: &str,
        media_ids_json: &str,
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::upsert");
        sqlx::query(
            "INSERT INTO auto_collection (kind, label, description, media_ids_json, pinned, ignored, updated_at) \
             VALUES (?, ?, ?, ?, 0, 0, ?) \
             ON CONFLICT (kind, label) DO UPDATE SET \
                description = excluded.description, \
                media_ids_json = excluded.media_ids_json, \
                updated_at = excluded.updated_at \
             WHERE auto_collection.description <> excluded.description \
                OR auto_collection.media_ids_json <> excluded.media_ids_json",
        )
        .bind(kind)
        .bind(label)
        .bind(description)
        .bind(media_ids_json)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_by_id(&self, id: i64) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::delete_by_id");
        sqlx::query("DELETE FROM auto_collection WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn set_pinned(&self, id: i64, pinned: bool) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::set_pinned");
        let res = sqlx::query("UPDATE auto_collection SET pinned = ?, updated_at = ? WHERE id = ?")
            .bind(if pinned { 1i64 } else { 0i64 })
            .bind(chrono::Utc::now().timestamp())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn set_ignored(&self, id: i64, ignored: bool) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::set_ignored");
        let res =
            sqlx::query("UPDATE auto_collection SET ignored = ?, updated_at = ? WHERE id = ?")
                .bind(if ignored { 1i64 } else { 0i64 })
                .bind(chrono::Utc::now().timestamp())
                .bind(id)
                .execute(&self.pool)
                .await?;
        Ok(res.rows_affected() > 0)
    }

    /// 规则一"同月同地点"：location 标签 × 拍摄年 × 拍摄月，媒体数 ≥ min_count 的簇。
    pub async fn location_month_clusters(
        &self,
        min_count: i64,
    ) -> sqlx::Result<Vec<LocationMonthCluster>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_collection::location_month_clusters");
        query_as::<_, LocationMonthCluster>(
            "SELECT t.id AS tag_id, t.value AS location, m.taken_local_year AS year, \
                    substr(m.taken_local_md, 1, 2) AS month, COUNT(*) AS count \
             FROM tag t \
             JOIN media_tag mt ON mt.tag_id = t.id \
             JOIN media m ON m.id = mt.media_id \
             WHERE t.dimension = 'location' AND m.taken_local_year IS NOT NULL AND m.taken_local_md IS NOT NULL \
               AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             GROUP BY t.id, m.taken_local_year, substr(m.taken_local_md, 1, 2) \
             HAVING COUNT(*) >= ? \
             ORDER BY year DESC, month DESC, t.value ASC",
        )
        .bind(min_count)
        .fetch_all(&self.pool)
        .await
    }

    /// 某个地点标签在某年某月拍下的媒体 id（新的在前）。
    pub async fn media_ids_for_location_month(
        &self,
        tag_id: i64,
        year: i64,
        month: &str,
    ) -> sqlx::Result<Vec<i64>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_collection::media_ids_for_location_month");
        query_scalar(
            "SELECT m.id FROM media m JOIN media_tag mt ON mt.media_id = m.id \
             WHERE mt.tag_id = ? AND m.taken_local_year = ? AND substr(m.taken_local_md, 1, 2) = ? \
               AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY m.taken_at DESC, m.id DESC",
        )
        .bind(tag_id)
        .bind(year)
        .bind(month)
        .fetch_all(&self.pool)
        .await
    }

    /// 规则二"事件簇"：event 标签下媒体数 ≥ min_count 的标签。
    pub async fn event_clusters(&self, min_count: i64) -> sqlx::Result<Vec<EventCluster>> {
        let _timing_step = crate::timing::Step::new("repository::auto_collection::event_clusters");
        query_as::<_, EventCluster>(
            "SELECT t.id AS tag_id, t.value AS event, COUNT(*) AS count \
             FROM tag t JOIN media_tag mt ON mt.tag_id = t.id JOIN media m ON m.id = mt.media_id \
             WHERE t.dimension = 'event' AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             GROUP BY t.id HAVING COUNT(*) >= ? \
             ORDER BY count DESC, t.value ASC",
        )
        .bind(min_count)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn media_ids_for_tag(&self, tag_id: i64) -> sqlx::Result<Vec<i64>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_collection::media_ids_for_tag");
        query_scalar(
            "SELECT m.id FROM media m JOIN media_tag mt ON mt.media_id = m.id \
             WHERE mt.tag_id = ? AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY m.taken_at DESC, m.id DESC",
        )
        .bind(tag_id)
        .fetch_all(&self.pool)
        .await
    }

    /// 按 id 列表顺序取媒体行（只取存在的；隐藏过滤由业务层/调用方处理时用 `exclude_viewer_id`）。
    pub async fn media_rows_by_ids(
        &self,
        ids: &[i64],
        exclude_viewer_id: Option<&str>,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_collection::media_rows_by_ids");
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; ids.len()].join(",");
        let mut sql = format!(
            "SELECT {MEDIA_COLUMNS} FROM media WHERE id IN ({placeholders}) \
             AND deleted_at IS NULL AND live_companion_of IS NULL"
        );
        let mut binds: Vec<crate::repository::SqlBind> = ids
            .iter()
            .map(|id| crate::repository::SqlBind::Int(*id))
            .collect();
        if let Some(viewer) = exclude_viewer_id {
            sql.push_str(" AND ");
            sql.push_str(&crate::repository::not_hidden_condition("id"));
            binds.push(crate::repository::SqlBind::Text(viewer.to_string()));
        }
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                crate::repository::SqlBind::Int(v) => q.bind(v),
                crate::repository::SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }
}

impl AutoCollectionRepository {
    /// 给定 id 集合里可见（未删除、非伴生、排除该设备隐藏）的媒体 id；大列表按 500 分块查询。
    pub async fn visible_ids_by_ids(
        &self,
        ids: &[i64],
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<std::collections::HashSet<i64>> {
        let _timing_step =
            crate::timing::Step::new("repository::auto_collection::visible_ids_by_ids");
        let mut out = std::collections::HashSet::new();
        for chunk in ids.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let mut sql = format!(
                "SELECT id FROM media WHERE id IN ({placeholders}) \
                 AND deleted_at IS NULL AND live_companion_of IS NULL"
            );
            let mut binds: Vec<crate::repository::SqlBind> = chunk
                .iter()
                .map(|id| crate::repository::SqlBind::Int(*id))
                .collect();
            if let Some(viewer) = exclude_viewer {
                sql.push_str(" AND ");
                sql.push_str(&crate::repository::not_hidden_condition("id"));
                binds.push(crate::repository::SqlBind::Text(viewer.to_string()));
            }
            let mut q = query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql.as_str()));
            for b in binds {
                q = match b {
                    crate::repository::SqlBind::Int(v) => q.bind(v),
                    crate::repository::SqlBind::Text(v) => q.bind(v),
                };
            }
            out.extend(q.fetch_all(&self.pool).await?);
        }
        Ok(out)
    }
}
