//! 合集聚合查询 + collection_meta（简介 / 置顶）数据访问。
//! 合集本身没有表：由 tag + media_tag 聚合，再 LEFT JOIN 式地叠加 collection_meta。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::MediaRow;
use crate::repository::media::COLUMNS;
use crate::repository::tag::placeholders;
use crate::repository::{SqlBind, not_hidden_condition};

/// 一个合集的聚合结果：哪个标签、有多少媒体、最近一张拍摄时间（用来排序和选封面）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CollectionAgg {
    pub tag_id: i64,
    pub dimension: String,
    pub value: String,
    pub count: i64,
    pub latest_taken_at: i64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CollectionMetaRow {
    pub dimension: String,
    pub value: String,
    pub description: String,
    pub pinned_media_ids_json: String,
    pub updated_at: i64,
}

#[derive(Clone)]
pub struct CollectionRepository {
    pool: SqlitePool,
}

impl CollectionRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 所有有媒体的标签，按"最近有内容"排序（最近拍的照片在的合集排前面）。
    /// exclude_viewer：排除这台设备隐藏的媒体（数量和"最近拍摄时间"都按未隐藏的算）。
    pub async fn list_aggregates(
        &self,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<CollectionAgg>> {
        let _timing_step = crate::timing::Step::new("repository::collection::list_aggregates");
        let mut sql = String::from(
            "SELECT t.id AS tag_id, t.dimension AS dimension, t.value AS value, \
                    COUNT(m.id) AS count, MAX(m.taken_at) AS latest_taken_at \
             FROM tag t \
             JOIN media_tag mt ON mt.tag_id = t.id \
             JOIN media m ON m.id = mt.media_id",
        );
        sql.push_str(" WHERE m.deleted_at IS NULL AND m.live_companion_of IS NULL");
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("m.id"));
        }
        sql.push_str(" GROUP BY t.id HAVING COUNT(m.id) > 0");
        sql.push_str(" ORDER BY latest_taken_at DESC, t.dimension ASC, t.value ASC");
        let mut q = query_as::<_, CollectionAgg>(sqlx::AssertSqlSafe(sql.as_str()));
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_all(&self.pool).await
    }

    /// 标签名 FTS 命中的 tag id 列表。
    pub async fn fts_tag_ids(&self, match_query: &str) -> sqlx::Result<Vec<i64>> {
        let _timing_step = crate::timing::Step::new("repository::collection::fts_tag_ids");
        query_scalar("SELECT rowid FROM tag_fts WHERE tag_fts MATCH ?")
            .bind(match_query)
            .fetch_all(&self.pool)
            .await
    }

    /// 合集简介 FTS 命中的 (dimension, value) 集合。
    pub async fn fts_collection_meta_keys(
        &self,
        match_query: &str,
    ) -> sqlx::Result<Vec<(String, String)>> {
        let _timing_step =
            crate::timing::Step::new("repository::collection::fts_collection_meta_keys");
        query_as(
            "SELECT dimension, value FROM collection_meta_fts WHERE collection_meta_fts MATCH ?",
        )
        .bind(match_query)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn get_meta(
        &self,
        dimension: &str,
        value: &str,
    ) -> sqlx::Result<Option<CollectionMetaRow>> {
        let _timing_step = crate::timing::Step::new("repository::collection::get_meta");
        query_as::<_, CollectionMetaRow>(
            "SELECT dimension, value, description, pinned_media_ids_json, updated_at \
             FROM collection_meta WHERE dimension = ? AND value = ?",
        )
        .bind(dimension)
        .bind(value)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn upsert_meta(
        &self,
        dimension: &str,
        value: &str,
        description: &str,
        pinned_media_ids_json: &str,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::collection::upsert_meta");
        sqlx::query(
            "INSERT INTO collection_meta (dimension, value, description, pinned_media_ids_json, updated_at) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (dimension, value) DO UPDATE SET \
                description = excluded.description, \
                pinned_media_ids_json = excluded.pinned_media_ids_json, \
                updated_at = excluded.updated_at",
        )
        .bind(dimension)
        .bind(value)
        .bind(description)
        .bind(pinned_media_ids_json)
        .bind(chrono::Utc::now().timestamp())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_meta(&self, dimension: &str, value: &str) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::collection::delete_meta");
        sqlx::query("DELETE FROM collection_meta WHERE dimension = ? AND value = ?")
            .bind(dimension)
            .bind(value)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn count_tag_media(
        &self,
        tag_id: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::collection::count_tag_media");
        let mut sql = String::from(
            "SELECT COUNT(*) FROM media_tag mt JOIN media m ON m.id = mt.media_id \
             WHERE mt.tag_id = ? AND m.deleted_at IS NULL AND m.live_companion_of IS NULL",
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("m.id"));
        }
        let mut q = query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql.as_str())).bind(tag_id);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_one(&self.pool).await
    }

    /// 合集里最新拍摄的一张（没有置顶图时当封面）。
    pub async fn newest_media_for_tag(
        &self,
        tag_id: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::collection::newest_media_for_tag");
        let mut sql = format!(
            "SELECT {COLUMNS} FROM media m JOIN media_tag mt ON mt.media_id = m.id \
             WHERE mt.tag_id = ? AND m.deleted_at IS NULL AND m.live_companion_of IS NULL"
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("m.id"));
        }
        sql.push_str(" ORDER BY m.taken_at DESC, m.id DESC LIMIT 1");
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str())).bind(tag_id);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_optional(&self.pool).await
    }

    /// 按 id 批量取媒体行（顺序不保证，调用方自己重排）。
    pub async fn list_media_by_ids(&self, ids: &[i64]) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::collection::list_media_by_ids");
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE id IN ({}) \
             AND deleted_at IS NULL AND live_companion_of IS NULL",
            placeholders(ids.len())
        );
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in ids {
            q = q.bind(*id);
        }
        q.fetch_all(&self.pool).await
    }

    /// 给定的 id 里，哪些确实属于这个标签（置顶图失效过滤用）。
    /// exclude_viewer：这台设备隐藏掉的媒体不算（置顶里会跳过它）。
    pub async fn filter_ids_in_tag(
        &self,
        tag_id: i64,
        ids: &[i64],
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<i64>> {
        let _timing_step = crate::timing::Step::new("repository::collection::filter_ids_in_tag");
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut sql = format!(
            "SELECT media_id FROM media_tag WHERE tag_id = ? AND media_id IN ({}) \
             AND media_id IN (SELECT id FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL)",
            placeholders(ids.len())
        );
        let mut binds: Vec<SqlBind> = vec![SqlBind::Int(tag_id)];
        binds.extend(ids.iter().map(|id| SqlBind::Int(*id)));
        if let Some(viewer) = exclude_viewer {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("media_id"));
            binds.push(SqlBind::Text(viewer.to_string()));
        }
        let mut q = query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                SqlBind::Int(v) => q.bind(v),
                SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }

    pub async fn tag_contains_media(&self, tag_id: i64, media_id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::collection::tag_contains_media");
        let n: i64 = query_scalar(
            "SELECT COUNT(*) FROM media_tag WHERE tag_id = ? AND media_id = ? \
             AND media_id IN (SELECT id FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL)",
        )
        .bind(tag_id)
        .bind(media_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(n > 0)
    }

    /// 合集时间轴的游标分页（排序/游标规则和时间轴完全相同：ORDER BY taken_at DESC/ASC, id）。
    pub async fn list_media_page_for_tag(
        &self,
        tag_id: i64,
        cursor: Option<(i64, i64)>,
        limit: i64,
        desc: bool,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::collection::list_media_page_for_tag");
        let (cursor_cond, order) = if desc {
            (
                "(?2 IS NULL OR m.taken_at < ?2 OR (m.taken_at = ?2 AND m.id < ?3))",
                "ORDER BY m.taken_at DESC, m.id DESC",
            )
        } else {
            (
                "(?2 IS NULL OR m.taken_at > ?2 OR (m.taken_at = ?2 AND m.id > ?3))",
                "ORDER BY m.taken_at ASC, m.id ASC",
            )
        };
        let hidden_cond = if exclude_viewer.is_some() {
            format!(" AND {}", not_hidden_condition("m.id").replace('?', "?5"))
        } else {
            String::new()
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM media m JOIN media_tag mt ON mt.media_id = m.id \
             WHERE mt.tag_id = ?1 AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
               AND {cursor_cond}{hidden_cond} {order} LIMIT ?4"
        );
        let c_taken: Option<i64> = cursor.map(|c| c.0);
        let c_id: Option<i64> = cursor.map(|c| c.1);
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(tag_id)
            .bind(c_taken)
            .bind(c_id)
            .bind(limit);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_all(&self.pool).await
    }
}

/// 合集摘要批量查询辅助：一次取回全部 meta 与各标签最新封面，避免每合集 N+1 查询。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TagMediaRow {
    pub tag_id: i64,
    #[sqlx(flatten)]
    pub media: MediaRow,
}

impl CollectionRepository {
    /// 全部合集的 collection_meta（一次查询）。
    pub async fn list_all_meta(&self) -> sqlx::Result<Vec<CollectionMetaRow>> {
        let _timing_step = crate::timing::Step::new("repository::collection::list_all_meta");
        query_as::<_, CollectionMetaRow>(
            "SELECT dimension, value, description, pinned_media_ids_json, updated_at \
             FROM collection_meta",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 给定标签集合，各自取最新拍摄的一张可见媒体（排除隐藏）；只返回有媒体的标签。
    pub async fn newest_media_for_tags(
        &self,
        tag_ids: &[i64],
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<TagMediaRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::collection::newest_media_for_tags");
        if tag_ids.is_empty() {
            return Ok(Vec::new());
        }
        let prefixed = COLUMNS
            .split(", ")
            .map(|c| format!("m.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut sql = format!(
            "SELECT tag_id, {COLUMNS} FROM ( \
                SELECT mt.tag_id AS tag_id, {prefixed}, \
                       ROW_NUMBER() OVER (PARTITION BY mt.tag_id ORDER BY m.taken_at DESC, m.id DESC) AS rn \
                FROM media m JOIN media_tag mt ON mt.media_id = m.id \
                WHERE mt.tag_id IN ({}) AND m.deleted_at IS NULL AND m.live_companion_of IS NULL",
            placeholders(tag_ids.len())
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("m.id"));
        }
        sql.push_str(") WHERE rn = 1");
        let mut binds: Vec<SqlBind> = tag_ids.iter().map(|id| SqlBind::Int(*id)).collect();
        if let Some(viewer) = exclude_viewer {
            binds.push(SqlBind::Text(viewer.to_string()));
        }
        let mut q = query_as::<_, TagMediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                SqlBind::Int(v) => q.bind(v),
                SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }

    /// 批量校验 (tag_id, media_id) 对是否属于该合集且媒体可见（排除隐藏）。
    pub async fn valid_tag_media_pairs(
        &self,
        tag_ids: &[i64],
        media_ids: &[i64],
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<(i64, i64)>> {
        let _timing_step =
            crate::timing::Step::new("repository::collection::valid_tag_media_pairs");
        if tag_ids.is_empty() || media_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut sql = format!(
            "SELECT mt.tag_id, mt.media_id FROM media_tag mt \
             JOIN media m ON m.id = mt.media_id \
             WHERE mt.tag_id IN ({}) AND mt.media_id IN ({}) \
               AND m.deleted_at IS NULL AND m.live_companion_of IS NULL",
            placeholders(tag_ids.len()),
            placeholders(media_ids.len())
        );
        let mut binds: Vec<SqlBind> = Vec::new();
        binds.extend(tag_ids.iter().map(|id| SqlBind::Int(*id)));
        binds.extend(media_ids.iter().map(|id| SqlBind::Int(*id)));
        if let Some(viewer) = exclude_viewer {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("m.id"));
            binds.push(SqlBind::Text(viewer.to_string()));
        }
        let mut q = query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                SqlBind::Int(v) => q.bind(v),
                SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }
}
