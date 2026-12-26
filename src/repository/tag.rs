//! 标签（tag）与 媒体-标签 关联（media_tag）的数据访问，以及待整理队列查询。

use std::collections::HashMap;

use sqlx::{SqlitePool, query_as};

use crate::models::{MediaRow, TagBrief, TagWithCount};
use crate::repository::media::COLUMNS;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TagRow {
    pub id: i64,
    pub dimension: String,
    pub value: String,
}

pub fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// 把 (media_id, 标签) 列表按 media_id 分组（业务层用）。
pub fn group_tags_by_media(rows: Vec<(i64, TagBrief)>) -> HashMap<i64, Vec<TagBrief>> {
    let mut map: HashMap<i64, Vec<TagBrief>> = HashMap::new();
    for (media_id, tag) in rows {
        map.entry(media_id).or_default().push(tag);
    }
    map
}

#[derive(Clone)]
pub struct TagRepository {
    pool: SqlitePool,
}

impl TagRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 所有标签 + 关联媒体数（后台标签管理用）。
    pub async fn list_tags(&self) -> sqlx::Result<Vec<TagWithCount>> {
        let _timing_step = crate::timing::Step::new("repository::tag::list_tags");
        query_as::<_, TagWithCount>(
            "SELECT t.id AS id, t.dimension AS dimension, t.value AS value, t.auto AS auto, \
                    COUNT(m.id) AS count \
             FROM tag t \
             LEFT JOIN media_tag mt ON mt.tag_id = t.id \
             LEFT JOIN media m ON m.id = mt.media_id \
                 AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             GROUP BY t.id ORDER BY t.dimension ASC, t.value ASC",
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn find_tag(&self, dimension: &str, value: &str) -> sqlx::Result<Option<TagRow>> {
        let _timing_step = crate::timing::Step::new("repository::tag::find_tag");
        query_as::<_, TagRow>(
            "SELECT id, dimension, value FROM tag WHERE dimension = ? AND value = ?",
        )
        .bind(dimension)
        .bind(value)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn get_tag(&self, id: i64) -> sqlx::Result<Option<TagRow>> {
        let _timing_step = crate::timing::Step::new("repository::tag::get_tag");
        query_as::<_, TagRow>("SELECT id, dimension, value FROM tag WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 标签不存在就创建；已存在直接返回。返回 (标签行, 是否新建)。
    pub async fn upsert_tag(&self, dimension: &str, value: &str) -> sqlx::Result<(TagRow, bool)> {
        let _timing_step = crate::timing::Step::new("repository::tag::upsert_tag");
        let res = sqlx::query(
            "INSERT INTO tag (dimension, value, created_at) VALUES (?, ?, ?) \
             ON CONFLICT (dimension, value) DO NOTHING",
        )
        .bind(dimension)
        .bind(value)
        .bind(chrono::Utc::now().timestamp())
        .execute(&self.pool)
        .await?;
        let row = self
            .find_tag(dimension, value)
            .await?
            .ok_or(sqlx::Error::RowNotFound)?;
        Ok((row, res.rows_affected() > 0))
    }

    /// 自动打标用：新建标签时带 auto 标记（已存在则原样返回，不改它原来的 auto 值）。
    pub async fn upsert_tag_with_auto(
        &self,
        dimension: &str,
        value: &str,
        auto: bool,
    ) -> sqlx::Result<(TagRow, bool)> {
        let _timing_step = crate::timing::Step::new("repository::tag::upsert_tag_with_auto");
        let res = sqlx::query(
            "INSERT INTO tag (dimension, value, created_at, auto) VALUES (?, ?, ?, ?) \
             ON CONFLICT (dimension, value) DO NOTHING",
        )
        .bind(dimension)
        .bind(value)
        .bind(chrono::Utc::now().timestamp())
        .bind(if auto { 1i64 } else { 0i64 })
        .execute(&self.pool)
        .await?;
        let row = self
            .find_tag(dimension, value)
            .await?
            .ok_or(sqlx::Error::RowNotFound)?;
        Ok((row, res.rows_affected() > 0))
    }

    /// 合并标签：把 from 标签的所有媒体关联迁到 into 标签（同一维度，业务层先校验），
    /// 冲突的关联去重（已有的保留；目标是自动关联而来源是手动关联时升级为 manual），
    /// collection_meta 也随之迁移（目标没有 meta 就改名过去；两边都有则保留目标的，
    /// 目标简介/置顶为空时用来源的补上），最后删掉 from 标签。
    /// 返回 (迁入的新关联数, 去重掉的关联数)。
    pub async fn merge_tags(&self, from: &TagRow, into: &TagRow) -> sqlx::Result<(usize, usize)> {
        let _timing_step = crate::timing::Step::new("repository::tag::merge_tags");
        let mut tx = self.pool.begin().await?;

        let total_source: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM media_tag WHERE tag_id = ?")
                .bind(from.id)
                .fetch_one(&mut *tx)
                .await?;

        // 目标已有自动关联、来源是手动关联时，保留手动这个更强的来源
        sqlx::query(
            "UPDATE media_tag SET source = 'manual' \
             WHERE tag_id = ? AND source = 'auto' \
               AND media_id IN (SELECT media_id FROM media_tag WHERE tag_id = ? AND source = 'manual')",
        )
        .bind(into.id)
        .bind(from.id)
        .execute(&mut *tx)
        .await?;

        let res = sqlx::query(
            "INSERT OR IGNORE INTO media_tag (media_id, tag_id, source) \
             SELECT media_id, ?, source FROM media_tag WHERE tag_id = ?",
        )
        .bind(into.id)
        .bind(from.id)
        .execute(&mut *tx)
        .await?;
        let moved = res.rows_affected() as usize;

        sqlx::query("DELETE FROM media_tag WHERE tag_id = ?")
            .bind(from.id)
            .execute(&mut *tx)
            .await?;

        // collection_meta 迁移
        let source_meta: Option<(String, String)> = sqlx::query_as(
            "SELECT description, pinned_media_ids_json FROM collection_meta \
             WHERE dimension = ? AND value = ?",
        )
        .bind(&from.dimension)
        .bind(&from.value)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some((s_desc, s_pin)) = source_meta {
            let target_meta: Option<(String, String)> = sqlx::query_as(
                "SELECT description, pinned_media_ids_json FROM collection_meta \
                 WHERE dimension = ? AND value = ?",
            )
            .bind(&into.dimension)
            .bind(&into.value)
            .fetch_optional(&mut *tx)
            .await?;

            match target_meta {
                None => {
                    sqlx::query(
                        "UPDATE collection_meta SET value = ?, updated_at = ? \
                         WHERE dimension = ? AND value = ?",
                    )
                    .bind(&into.value)
                    .bind(chrono::Utc::now().timestamp())
                    .bind(&from.dimension)
                    .bind(&from.value)
                    .execute(&mut *tx)
                    .await?;
                }
                Some((t_desc, t_pin)) => {
                    let merged_desc = if t_desc.trim().is_empty() {
                        s_desc
                    } else {
                        t_desc
                    };
                    let t_pin_empty = {
                        let p = t_pin.trim();
                        p.is_empty() || p == "[]"
                    };
                    let merged_pin = if t_pin_empty && s_pin.trim() != "[]" {
                        s_pin
                    } else {
                        t_pin
                    };
                    sqlx::query(
                        "UPDATE collection_meta SET description = ?, pinned_media_ids_json = ?, updated_at = ? \
                         WHERE dimension = ? AND value = ?",
                    )
                    .bind(merged_desc)
                    .bind(merged_pin)
                    .bind(chrono::Utc::now().timestamp())
                    .bind(&into.dimension)
                    .bind(&into.value)
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query("DELETE FROM collection_meta WHERE dimension = ? AND value = ?")
                        .bind(&from.dimension)
                        .bind(&from.value)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }

        sqlx::query("DELETE FROM tag WHERE id = ?")
            .bind(from.id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        Ok((moved, total_source as usize - moved))
    }

    /// 删除标签（media_tag 由外键 ON DELETE CASCADE 自动清理）。返回是否真的删了一行。
    pub async fn delete_tag(&self, id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::tag::delete_tag");
        let res = sqlx::query("DELETE FROM tag WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn existing_media_count(&self, media_ids: &[i64]) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::tag::existing_media_count");
        if media_ids.is_empty() {
            return Ok(0);
        }
        let sql = format!(
            "SELECT COUNT(*) FROM media WHERE id IN ({}) \
             AND deleted_at IS NULL AND live_companion_of IS NULL",
            placeholders(media_ids.len())
        );
        let mut q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in media_ids {
            q = q.bind(*id);
        }
        q.fetch_one(&self.pool).await
    }

    /// 查一批媒体各自的标签（按 dimension, value 排序）。返回 (media_id, 标签)。
    pub async fn tags_for_media(&self, media_ids: &[i64]) -> sqlx::Result<Vec<(i64, TagBrief)>> {
        let _timing_step = crate::timing::Step::new("repository::tag::tags_for_media");
        if media_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT mt.media_id AS media_id, t.id AS id, t.dimension AS dimension, t.value AS value \
             FROM media_tag mt JOIN tag t ON t.id = mt.tag_id \
             WHERE mt.media_id IN ({}) ORDER BY t.dimension ASC, t.value ASC",
            placeholders(media_ids.len())
        );
        let mut q = query_as::<_, (i64, i64, String, String)>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in media_ids {
            q = q.bind(*id);
        }
        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|(media_id, id, dimension, value)| {
                (
                    media_id,
                    TagBrief {
                        id,
                        dimension,
                        value,
                    },
                )
            })
            .collect())
    }

    /// 批量打标的原子操作：在一个事务里给多个媒体加/删多个标签、可选更新 reviewed。
    /// 返回 (实际新增关联数, 实际删除关联数)。
    pub async fn apply_media_tags(
        &self,
        media_ids: &[i64],
        add_tag_ids: &[i64],
        remove_tag_ids: &[i64],
        mark_reviewed: Option<bool>,
    ) -> sqlx::Result<(usize, usize)> {
        let _timing_step = crate::timing::Step::new("repository::tag::apply_media_tags");
        if media_ids.is_empty() {
            return Ok((0, 0));
        }
        let mut tx = self.pool.begin().await?;
        let mut added = 0usize;
        let mut removed = 0usize;

        for &media_id in media_ids {
            for &tag_id in add_tag_ids {
                let res =
                    sqlx::query("INSERT OR IGNORE INTO media_tag (media_id, tag_id) VALUES (?, ?)")
                        .bind(media_id)
                        .bind(tag_id)
                        .execute(&mut *tx)
                        .await?;
                added += res.rows_affected() as usize;
            }
            for &tag_id in remove_tag_ids {
                let res = sqlx::query("DELETE FROM media_tag WHERE media_id = ? AND tag_id = ?")
                    .bind(media_id)
                    .bind(tag_id)
                    .execute(&mut *tx)
                    .await?;
                removed += res.rows_affected() as usize;
            }
        }

        if let Some(reviewed) = mark_reviewed {
            let sql = format!(
                "UPDATE media SET reviewed = ? WHERE id IN ({})",
                placeholders(media_ids.len())
            );
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(if reviewed {
                1i64
            } else {
                0i64
            });
            for id in media_ids {
                q = q.bind(*id);
            }
            q.execute(&mut *tx).await?;
        }

        tx.commit().await?;
        Ok((added, removed))
    }

    /// 待整理队列：还有未整理（reviewed = 0）媒体的本地日期，新的在前。
    /// 返回 (月-日 "MM-DD", 年)。
    pub async fn list_unreviewed_days(&self, limit: i64) -> sqlx::Result<Vec<(String, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::tag::list_unreviewed_days");
        query_as(
            "SELECT taken_local_md, taken_local_year FROM media \
             WHERE reviewed = 0 AND taken_local_md IS NOT NULL AND taken_local_year IS NOT NULL \
               AND deleted_at IS NULL AND live_companion_of IS NULL \
             GROUP BY taken_local_year, taken_local_md \
             ORDER BY taken_local_year DESC, taken_local_md DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    /// 某一天还没整理的媒体，新的在前。
    pub async fn list_unreviewed_by_day(
        &self,
        md: &str,
        year: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::tag::list_unreviewed_by_day");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE reviewed = 0 AND taken_local_md = ? AND taken_local_year = ? \
               AND deleted_at IS NULL AND live_companion_of IS NULL \
             ORDER BY taken_at DESC, id DESC LIMIT ?"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(md)
            .bind(year)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
    }
}
