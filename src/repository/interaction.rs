//! 家庭互动数据访问：评论、表情回应与家庭片单。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::FamilyComment;
use crate::repository::media::COLUMNS as MEDIA_COLUMNS;

#[derive(sqlx::FromRow)]
struct PickRow {
    #[sqlx(flatten)]
    media: crate::models::MediaRow,
    added_by: String,
    created_at: i64,
}

fn media_columns_prefixed(alias: &str) -> String {
    MEDIA_COLUMNS
        .split(", ")
        .map(|c| format!("{alias}.{c}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone)]
pub struct InteractionRepository {
    pool: SqlitePool,
}

impl InteractionRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn list_comments(
        &self,
        target_type: &str,
        target_id: i64,
    ) -> sqlx::Result<Vec<FamilyComment>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::list_comments");
        query_as::<_, FamilyComment>(
            "SELECT id, target_type, target_id, author, body, created_at \
             FROM family_comment WHERE target_type = ? AND target_id = ? \
             ORDER BY id ASC LIMIT 500",
        )
        .bind(target_type)
        .bind(target_id)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn add_comment(
        &self,
        target_type: &str,
        target_id: i64,
        author: &str,
        body: &str,
        now: i64,
    ) -> sqlx::Result<FamilyComment> {
        let _timing_step = crate::timing::Step::new("repository::interaction::add_comment");
        query_as::<_, FamilyComment>(
            "INSERT INTO family_comment (target_type, target_id, author, body, created_at) \
             VALUES (?, ?, ?, ?, ?) \
             RETURNING id, target_type, target_id, author, body, created_at",
        )
        .bind(target_type)
        .bind(target_id)
        .bind(author)
        .bind(body)
        .bind(now)
        .fetch_one(&self.pool)
        .await
    }

    /// 切换表情回应：设备已点过则取消，否则添加。返回切换后的状态。
    pub async fn toggle_reaction(
        &self,
        target_type: &str,
        target_id: i64,
        emoji: &str,
        viewer: &str,
        now: i64,
    ) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::interaction::toggle_reaction");
        let removed = sqlx::query(
            "DELETE FROM family_reaction \
             WHERE target_type = ? AND target_id = ? AND emoji = ? AND viewer_id = ?",
        )
        .bind(target_type)
        .bind(target_id)
        .bind(emoji)
        .bind(viewer)
        .execute(&self.pool)
        .await?
        .rows_affected()
            > 0;
        if removed {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO family_reaction (target_type, target_id, emoji, viewer_id, created_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(target_type)
        .bind(target_id)
        .bind(emoji)
        .bind(viewer)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    pub async fn reaction_counts(
        &self,
        target_type: &str,
        target_id: i64,
    ) -> sqlx::Result<Vec<(String, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::reaction_counts");
        query_as(
            "SELECT emoji, COUNT(*) AS count FROM family_reaction \
             WHERE target_type = ? AND target_id = ? \
             GROUP BY emoji ORDER BY count DESC, emoji ASC",
        )
        .bind(target_type)
        .bind(target_id)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn my_reactions(
        &self,
        target_type: &str,
        target_id: i64,
        viewer: &str,
    ) -> sqlx::Result<Vec<String>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::my_reactions");
        query_scalar(
            "SELECT emoji FROM family_reaction \
             WHERE target_type = ? AND target_id = ? AND viewer_id = ?",
        )
        .bind(target_type)
        .bind(target_id)
        .bind(viewer)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn list_picks(&self) -> sqlx::Result<Vec<(crate::models::MediaRow, String, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::list_picks");
        let sql = format!(
            "SELECT {}, fp.added_by, fp.created_at FROM family_pick fp \
             JOIN media m ON m.id = fp.media_id \
             WHERE m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY fp.created_at DESC, m.id DESC LIMIT 200",
            media_columns_prefixed("m")
        );
        let rows: Vec<PickRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.media, r.added_by, r.created_at))
            .collect())
    }

    pub async fn pick_count(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::interaction::pick_count");
        query_scalar("SELECT COUNT(*) FROM family_pick")
            .fetch_one(&self.pool)
            .await
    }

    /// 切换片单收藏；返回切换后的 (picked, count)。若媒体不可见返回 None。
    pub async fn toggle_pick(
        &self,
        media_id: i64,
        viewer: &str,
        now: i64,
    ) -> sqlx::Result<Option<(bool, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::toggle_pick");
        let exists: Option<i64> =
            query_scalar("SELECT id FROM media WHERE id = ? AND deleted_at IS NULL")
                .bind(media_id)
                .fetch_optional(&self.pool)
                .await?;
        if exists.is_none() {
            return Ok(None);
        }
        let removed = sqlx::query("DELETE FROM family_pick WHERE media_id = ?")
            .bind(media_id)
            .execute(&self.pool)
            .await?
            .rows_affected()
            > 0;
        let picked = if removed {
            false
        } else {
            sqlx::query(
                "INSERT OR REPLACE INTO family_pick (media_id, added_by, created_at) \
                 VALUES (?, ?, ?)",
            )
            .bind(media_id)
            .bind(viewer)
            .bind(now)
            .execute(&self.pool)
            .await?;
            true
        };
        let count: i64 = query_scalar("SELECT COUNT(*) FROM family_pick")
            .fetch_one(&self.pool)
            .await?;
        Ok(Some((picked, count)))
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RecentReaction {
    pub target_type: String,
    pub target_id: i64,
    pub emoji: String,
    pub viewer_id: String,
    pub created_at: i64,
}

impl InteractionRepository {
    pub async fn recent_comments(&self, limit: i64) -> sqlx::Result<Vec<FamilyComment>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::recent_comments");
        query_as::<_, FamilyComment>(
            "SELECT id, target_type, target_id, author, body, created_at \
             FROM family_comment ORDER BY id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn recent_reactions(&self, limit: i64) -> sqlx::Result<Vec<RecentReaction>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::recent_reactions");
        query_as::<_, RecentReaction>(
            "SELECT target_type, target_id, emoji, viewer_id, created_at \
             FROM family_reaction ORDER BY created_at DESC, rowid DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn recent_picks(
        &self,
        limit: i64,
    ) -> sqlx::Result<Vec<(crate::models::MediaRow, String, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::interaction::recent_picks");
        let sql = format!(
            "SELECT {}, fp.added_by, fp.created_at FROM family_pick fp \
             JOIN media m ON m.id = fp.media_id \
             WHERE m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY fp.created_at DESC, m.id DESC LIMIT ?",
            media_columns_prefixed("m")
        );
        let rows: Vec<PickRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.media, r.added_by, r.created_at))
            .collect())
    }
}
