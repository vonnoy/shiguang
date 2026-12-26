//! 帖子（post）与 帖子-媒体（post_media）的数据访问，以及混合流"帖子路"的查询。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::MediaRow;
use crate::repository::media::COLUMNS as MEDIA_COLUMNS;
use crate::repository::tag::placeholders;
use crate::repository::{StreamFilter, filter_condition};

pub const POST_COLUMNS: &str = "id, title, body, status, published_at, published_local_md, \
    published_local_year, cover_media_id, taken_from, taken_to, featured, created_at, updated_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PostRow {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub status: String,
    pub published_at: Option<i64>,
    pub published_local_md: Option<String>,
    pub published_local_year: Option<i64>,
    pub cover_media_id: Option<i64>,
    pub taken_from: Option<i64>,
    pub taken_to: Option<i64>,
    pub featured: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 混合流帖子路的行：帖子本身 + 用于排序的"有效时间"（精选帖会按周期刷新）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PostFeedRow {
    #[sqlx(flatten)]
    pub post: PostRow,
    pub sort_ts: i64,
}

/// 一次事务里：替换帖子内媒体顺序 + 更新帖子内容字段（标题、正文、封面、拍摄范围、精选）。
#[allow(clippy::too_many_arguments)]
#[derive(Clone)]
pub struct PostRepository {
    pool: SqlitePool,
}

impl PostRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn get(&self, id: i64) -> sqlx::Result<Option<PostRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::get");
        let sql = format!("SELECT {POST_COLUMNS} FROM post WHERE id = ?");
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn list_all(&self) -> sqlx::Result<Vec<PostRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::list_all");
        let sql = format!("SELECT {POST_COLUMNS} FROM post ORDER BY updated_at DESC, id DESC");
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    /// 新建空草稿（还没有媒体，没有标题正文），返回 id。
    pub async fn insert_draft(&self, now: i64) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::post::insert_draft");
        query_scalar(
            "INSERT INTO post (title, body, status, featured, created_at, updated_at) \
             VALUES ('', '', 'draft', 0, ?, ?) RETURNING id",
        )
        .bind(now)
        .bind(now)
        .fetch_one(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn save_with_media(
        &self,
        id: i64,
        title: &str,
        body: &str,
        featured: bool,
        cover_media_id: Option<i64>,
        taken_from: Option<i64>,
        taken_to: Option<i64>,
        media_ids: &[i64],
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::post::save_with_media");
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM post_media WHERE post_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for (position, media_id) in media_ids.iter().enumerate() {
            sqlx::query("INSERT INTO post_media (post_id, media_id, position) VALUES (?, ?, ?)")
                .bind(id)
                .bind(*media_id)
                .bind(position as i64)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE post SET title = ?, body = ?, featured = ?, cover_media_id = ?, \
             taken_from = ?, taken_to = ?, updated_at = ? WHERE id = ?",
        )
        .bind(title)
        .bind(body)
        .bind(if featured { 1i64 } else { 0i64 })
        .bind(cover_media_id)
        .bind(taken_from)
        .bind(taken_to)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// 发布：写入发布时间和本地月日/年（"那年今日"匹配帖子用）。
    pub async fn set_published(
        &self,
        id: i64,
        published_at: i64,
        local_md: &str,
        local_year: i64,
        now: i64,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::post::set_published");
        sqlx::query(
            "UPDATE post SET status = 'published', published_at = ?, published_local_md = ?, \
             published_local_year = ?, updated_at = ? WHERE id = ?",
        )
        .bind(published_at)
        .bind(local_md)
        .bind(local_year)
        .bind(now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 撤回草稿：清掉发布信息（再次发布会拿新的发布时间）。
    pub async fn set_draft(&self, id: i64, now: i64) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::post::set_draft");
        sqlx::query(
            "UPDATE post SET status = 'draft', published_at = NULL, published_local_md = NULL, \
             published_local_year = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_post(&self, id: i64) -> sqlx::Result<bool> {
        let _timing_step = crate::timing::Step::new("repository::post::delete_post");
        let res = sqlx::query("DELETE FROM post WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn media_ids_for_post(&self, post_id: i64) -> sqlx::Result<Vec<i64>> {
        let _timing_step = crate::timing::Step::new("repository::post::media_ids_for_post");
        query_scalar(
            "SELECT media_id FROM post_media WHERE post_id = ? \
             AND media_id IN (SELECT id FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL) \
             ORDER BY position ASC",
        )
        .bind(post_id)
        .fetch_all(&self.pool)
        .await
    }

    pub async fn media_rows_for_post(&self, post_id: i64) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::media_rows_for_post");
        let sql = format!(
            "SELECT {MEDIA_COLUMNS} FROM media m JOIN post_media pm ON pm.media_id = m.id \
             WHERE pm.post_id = ? AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY pm.position ASC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(post_id)
            .fetch_all(&self.pool)
            .await
    }

    /// 一批帖子各自的媒体 id（按帖子内顺序），返回 (post_id, media_id)。
    /// 排除回收站与 Live 伴生视频。
    pub async fn media_ids_by_post(&self, post_ids: &[i64]) -> sqlx::Result<Vec<(i64, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::post::media_ids_by_post");
        if post_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT pm.post_id, pm.media_id FROM post_media pm JOIN media m ON m.id = pm.media_id \
             WHERE pm.post_id IN ({}) AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             ORDER BY pm.post_id ASC, pm.position ASC",
            placeholders(post_ids.len())
        );
        let mut q = query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in post_ids {
            q = q.bind(*id);
        }
        q.fetch_all(&self.pool).await
    }

    /// 一批帖子各自的媒体数量。
    pub async fn counts_by_post(&self, post_ids: &[i64]) -> sqlx::Result<Vec<(i64, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::post::counts_by_post");
        if post_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT pm.post_id, COUNT(*) FROM post_media pm JOIN media m ON m.id = pm.media_id \
             WHERE pm.post_id IN ({}) AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
             GROUP BY pm.post_id",
            placeholders(post_ids.len())
        );
        let mut q = query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in post_ids {
            q = q.bind(*id);
        }
        q.fetch_all(&self.pool).await
    }

    /// 这张媒体出现在哪些**已发布**帖子里（媒体详情页 / 媒体卡片角标用）。
    pub async fn post_refs_for_media(&self, media_id: i64) -> sqlx::Result<Vec<(i64, String)>> {
        let _timing_step = crate::timing::Step::new("repository::post::post_refs_for_media");
        query_as(
            "SELECT p.id, p.title FROM post_media pm JOIN post p ON p.id = pm.post_id \
             WHERE pm.media_id = ? AND p.status = 'published' \
             ORDER BY p.published_at DESC, p.id DESC",
        )
        .bind(media_id)
        .fetch_all(&self.pool)
        .await
    }

    /// 批量版：一批媒体各自出现在哪些已发布帖子里，返回 (media_id, post_id, title)。
    pub async fn post_refs_for_media_ids(
        &self,
        media_ids: &[i64],
    ) -> sqlx::Result<Vec<(i64, i64, String)>> {
        let _timing_step = crate::timing::Step::new("repository::post::post_refs_for_media_ids");
        if media_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT pm.media_id, p.id, p.title FROM post_media pm JOIN post p ON p.id = pm.post_id \
             WHERE pm.media_id IN ({}) AND p.status = 'published' \
             ORDER BY p.published_at DESC, p.id DESC",
            placeholders(media_ids.len())
        );
        let mut q = query_as::<_, (i64, i64, String)>(sqlx::AssertSqlSafe(sql.as_str()));
        for id in media_ids {
            q = q.bind(*id);
        }
        q.fetch_all(&self.pool).await
    }

    /// 混合流的"帖子路"：只取已发布帖子，排序键 sort_ts：
    /// - 普通帖 = published_at
    /// - 精选帖 = published_at + floor((now - published_at) / period) * period
    ///   （也就是每满一个 period 周期，排序时间刷新到当前周期刻度——每隔 period 重新回到流靠前位置，
    ///   周期逻辑与 service::post::effective_sort_ts 完全一致，两端都有单测锁住）
    pub async fn list_posts_stream(
        &self,
        filter: StreamFilter,
        desc: bool,
        now: i64,
        period_secs: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<PostFeedRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::list_posts_stream");
        let mut sql = String::from(
            "SELECT id, title, body, status, published_at, published_local_md, published_local_year, \
                    cover_media_id, taken_from, taken_to, featured, created_at, updated_at, sort_ts \
             FROM ( \
                SELECT p.*, \
                       CASE WHEN p.featured = 1 AND ? > p.published_at \
                            THEN p.published_at + ((? - p.published_at) / ?) * ? \
                            ELSE p.published_at END AS sort_ts \
                FROM post p WHERE p.status = 'published' AND p.published_at IS NOT NULL \
             )",
        );
        let mut binds: Vec<i64> = vec![now, now, period_secs, period_secs];
        if let Some((cond, values)) = filter_condition(filter, "sort_ts") {
            sql.push_str(" WHERE ");
            sql.push_str(&cond);
            binds.extend(values);
        }
        sql.push_str(if desc {
            " ORDER BY sort_ts DESC, id DESC LIMIT ?"
        } else {
            " ORDER BY sort_ts ASC, id ASC LIMIT ?"
        });
        binds.push(limit);

        let mut q = query_as::<_, PostFeedRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for v in binds {
            q = q.bind(v);
        }
        q.fetch_all(&self.pool).await
    }

    /// "那年今日"：往年同月同日发布的帖子，年份 + 数量，从近到远。
    pub async fn post_years_on_md(
        &self,
        md: &str,
        before_year: i64,
        max_years: i64,
    ) -> sqlx::Result<Vec<(i64, i64)>> {
        let _timing_step = crate::timing::Step::new("repository::post::post_years_on_md");
        query_as(
            "SELECT published_local_year, COUNT(*) FROM post \
             WHERE status = 'published' AND published_local_md = ? AND published_local_year < ? \
             GROUP BY published_local_year ORDER BY published_local_year DESC LIMIT ?",
        )
        .bind(md)
        .bind(before_year)
        .bind(max_years)
        .fetch_all(&self.pool)
        .await
    }

    /// 某年同月同日发布的帖子，新的在前。
    pub async fn list_published_by_local_day(
        &self,
        md: &str,
        year: i64,
        limit: i64,
    ) -> sqlx::Result<Vec<PostRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::post::list_published_by_local_day");
        let sql = format!(
            "SELECT {POST_COLUMNS} FROM post \
             WHERE status = 'published' AND published_local_md = ? AND published_local_year = ? \
             ORDER BY published_at DESC, id DESC LIMIT ?"
        );
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(md)
            .bind(year)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
    }

    pub async fn count_published_by_local_day(&self, md: &str, year: i64) -> sqlx::Result<i64> {
        let _timing_step =
            crate::timing::Step::new("repository::post::count_published_by_local_day");
        query_scalar(
            "SELECT COUNT(*) FROM post \
             WHERE status = 'published' AND published_local_md = ? AND published_local_year = ?",
        )
        .bind(md)
        .bind(year)
        .fetch_one(&self.pool)
        .await
    }

    /// 浏览者搜索——已发布帖子标题/正文包含关键词（调用方传已转义的 LIKE 模式，带上 ESCAPE '\'）。
    pub async fn search_published(
        &self,
        like_pattern: &str,
        limit: i64,
    ) -> sqlx::Result<Vec<PostRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::search_published");
        let sql = format!(
            "SELECT {POST_COLUMNS} FROM post \
             WHERE status = 'published' AND (title LIKE ? ESCAPE '\\' OR body LIKE ? ESCAPE '\\') \
             ORDER BY published_at DESC, id DESC LIMIT ?"
        );
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(like_pattern)
            .bind(like_pattern)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
    }

    /// FTS5（trigram）全文搜索已发布帖子；match_query 为 FTS 查询表达式。
    pub async fn search_published_fts(
        &self,
        match_query: &str,
        limit: i64,
    ) -> sqlx::Result<Vec<PostRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::search_published_fts");
        let sql = format!(
            "SELECT {} FROM post JOIN post_fts ON post_fts.rowid = post.id \
             WHERE post.status = 'published' AND post_fts MATCH ? \
             ORDER BY post.published_at DESC, post.id DESC LIMIT ?",
            POST_COLUMNS
                .split(", ")
                .map(|c| format!("post.{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(match_query)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
    }

    /// TV 模式用——所有已发布精选帖（新的在前）。
    pub async fn list_published_featured(&self, limit: i64) -> sqlx::Result<Vec<PostRow>> {
        let _timing_step = crate::timing::Step::new("repository::post::list_published_featured");
        let sql = format!(
            "SELECT {POST_COLUMNS} FROM post \
             WHERE status = 'published' AND featured = 1 AND published_at IS NOT NULL \
             ORDER BY published_at DESC, id DESC LIMIT ?"
        );
        query_as::<_, PostRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(limit)
            .fetch_all(&self.pool)
            .await
    }
}
