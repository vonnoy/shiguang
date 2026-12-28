//! 媒体查询：分页、归档、首页聚合、相邻媒体、重复分组与巡检查询。

use sqlx::{query_as, query_scalar};

use super::{ArchiveCountRow, COLUMNS, IndexedSkippedRow, MediaRepository, ScanPathRow};
use crate::models::MediaRow;
use crate::repository::{
    SqlBind, StreamFilter, filter_condition, not_hidden_condition, visible_media_condition,
};

impl MediaRepository {
    /// 时间轴游标分页查询。
    ///
    /// 游标是 (taken_at, id) 二元组——同一秒可能有多张照片，只按 taken_at 会漏/重，
    /// 所以带上 id 做稳定排序键。`desc=true` 取比游标更旧的一页，`false` 取更新的一页。
    /// 游标为 None 表示第一页。
    pub async fn list_page(
        &self,
        cursor: Option<(i64, i64)>,
        limit: i64,
        desc: bool,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::list_page");
        // INDEXED BY：明确使用「可见媒体 + 时间轴排序」部分索引（见 migrations/0012、0013）。
        // 不加提示时 SQLite 会因 live_companion_of IS NULL 而选 idx_media_live_companion + 临时 B 树排序。
        let mut sql = format!(
            "SELECT {COLUMNS} FROM media INDEXED BY idx_media_visible_taken WHERE {}",
            visible_media_condition("")
        );
        let mut binds: Vec<SqlBind> = Vec::new();
        if let Some((taken_at, id)) = cursor {
            // 行值比较等价于 (taken_at < ? OR (taken_at = ? AND id < ?))，但能走索引范围查找
            sql.push_str(if desc {
                " AND (taken_at, id) < (?, ?)"
            } else {
                " AND (taken_at, id) > (?, ?)"
            });
            binds.push(SqlBind::Int(taken_at));
            binds.push(SqlBind::Int(id));
        }
        if let Some(viewer) = exclude_viewer {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("id"));
            binds.push(SqlBind::Text(viewer.to_string()));
        }
        sql.push_str(if desc {
            " ORDER BY taken_at DESC, id DESC LIMIT ?"
        } else {
            " ORDER BY taken_at ASC, id ASC LIMIT ?"
        });
        binds.push(SqlBind::Int(limit));
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                SqlBind::Int(v) => q.bind(v),
                SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }

    pub async fn count(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::count");
        query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    /// 混合流的"媒体路"：按 taken_at（倒序/正序）取一页，游标条件由 StreamFilter 给出。
    /// exclude_viewer：排除这台设备隐藏过的媒体。隐藏过滤放在 SQL 里，分页 limit+1 才准。
    pub async fn list_stream(
        &self,
        filter: StreamFilter,
        desc: bool,
        limit: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::list_stream");
        // 部分索引直接按 (taken_at DESC, id DESC) 存储可见行，排序无需临时 B 树
        let mut sql = format!("SELECT {COLUMNS} FROM media INDEXED BY idx_media_visible_taken");
        let mut binds: Vec<SqlBind> = Vec::new();
        let mut where_parts: Vec<String> = vec![visible_media_condition("")];
        if let Some((cond, values)) = filter_condition(filter, "taken_at") {
            where_parts.push(cond);
            binds.extend(values.into_iter().map(SqlBind::Int));
        }
        if let Some(viewer) = exclude_viewer {
            where_parts.push(not_hidden_condition("id"));
            binds.push(SqlBind::Text(viewer.to_string()));
        }
        if !where_parts.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&where_parts.join(" AND "));
        }
        sql.push_str(if desc {
            " ORDER BY taken_at DESC, id DESC LIMIT ?"
        } else {
            " ORDER BY taken_at ASC, id ASC LIMIT ?"
        });
        binds.push(SqlBind::Int(limit));
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for b in binds {
            q = match b {
                SqlBind::Int(v) => q.bind(v),
                SqlBind::Text(v) => q.bind(v),
            };
        }
        q.fetch_all(&self.pool).await
    }

    /// 某本地月日、某一年拍摄的媒体，新的在前。
    /// 走 idx_media_local_md (taken_local_md, taken_local_year) 索引。
    pub async fn list_by_local_day(
        &self,
        md: &str,
        year: i64,
        limit: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::media::queries::list_by_local_day");
        let mut sql = format!(
            "SELECT {COLUMNS} FROM media WHERE deleted_at IS NULL AND live_companion_of IS NULL \
             AND taken_local_md = ? AND taken_local_year = ?"
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("id"));
        }
        sql.push_str(" ORDER BY taken_at DESC, id DESC LIMIT ?");
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(md)
            .bind(year);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.bind(limit).fetch_all(&self.pool).await
    }

    /// 最新一条媒体（按拍摄时间），"今天没有内容时退到最近一天"用。
    pub async fn latest(&self, exclude_viewer: Option<&str>) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::latest");
        let mut sql = format!(
            "SELECT {COLUMNS} FROM media INDEXED BY idx_media_visible_taken WHERE {}",
            visible_media_condition("")
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("id"));
        }
        sql.push_str(" ORDER BY taken_at DESC, id DESC LIMIT 1");
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_optional(&self.pool).await
    }

    /// "那年今日"：往年同月同日有内容的年份 + 每年条数，年份从近到远。
    pub async fn on_this_day_years(
        &self,
        md: &str,
        before_year: i64,
        max_years: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<(i64, i64)>> {
        let _timing_step =
            crate::timing::Step::new("repository::media::queries::on_this_day_years");
        let mut sql = String::from(
            "SELECT taken_local_year, COUNT(*) FROM media \
             WHERE deleted_at IS NULL AND live_companion_of IS NULL \
               AND taken_local_md = ? AND taken_local_year < ?",
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("id"));
        }
        sql.push_str(" GROUP BY taken_local_year ORDER BY taken_local_year DESC LIMIT ?");
        let mut q = sqlx::query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(md)
            .bind(before_year);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.bind(max_years).fetch_all(&self.pool).await
    }

    /// 入库时间落在 [start, end) 内的媒体路径（UTC Unix 秒），用于"今天新增"横幅。
    pub async fn paths_created_between(
        &self,
        start: i64,
        end: i64,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<String>> {
        let _timing_step =
            crate::timing::Step::new("repository::media::queries::paths_created_between");
        let mut sql = String::from(
            "SELECT path FROM media INDEXED BY idx_media_visible_created_at \
             WHERE deleted_at IS NULL AND live_companion_of IS NULL \
             AND created_at >= ? AND created_at < ?",
        );
        if exclude_viewer.is_some() {
            sql.push_str(" AND ");
            sql.push_str(&not_hidden_condition("id"));
        }
        let mut q = query_scalar::<_, String>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(start)
            .bind(end);
        if let Some(viewer) = exclude_viewer {
            q = q.bind(viewer.to_string());
        }
        q.fetch_all(&self.pool).await
    }

    /// 真删数据库里的媒体行（起正常情况下走软删/回收站；保留给工具/测试用），返回被删的行。
    /// post_media / hidden_media 由外键级联删除；post.cover_media_id 置 NULL。
    pub async fn delete_returning(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::delete_returning");
        let sql = format!("DELETE FROM media WHERE id = ? RETURNING {COLUMNS}");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 找一张照片的 Live Photo 伴生视频（未删除；正常列表里被排除，只给详情页"实况"用）。
    pub async fn live_companion(&self, photo_id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::live_companion");
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE live_companion_of = ? AND deleted_at IS NULL \
             ORDER BY id ASC LIMIT 1"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(photo_id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 归档计数读预聚合表 `media_archive_counts`（migrations/0014，由触发器随 media 增删改维护），
    /// 查询代价与媒体总数无关；排除某设备隐藏媒体时减去该设备的隐藏条数即可。
    pub async fn archive_counts(
        &self,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<Vec<ArchiveCountRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::archive_counts");
        match exclude_viewer {
            None => {
                query_as::<_, ArchiveCountRow>(
                    "SELECT taken_local_year AS year, month, count \
                     FROM media_archive_counts WHERE count > 0 \
                     ORDER BY taken_local_year DESC, month DESC",
                )
                .fetch_all(&self.pool)
                .await
            }
            Some(viewer) => {
                query_as::<_, ArchiveCountRow>(
                    "SELECT a.taken_local_year AS year, a.month AS month, \
                            a.count - COALESCE(h.hidden_count, 0) AS count \
                     FROM media_archive_counts a \
                     LEFT JOIN ( \
                         SELECT m.taken_local_year AS y, substr(m.taken_local_md, 1, 2) AS mo, \
                                COUNT(*) AS hidden_count \
                         FROM hidden_media hm JOIN media m ON m.id = hm.media_id \
                         WHERE hm.viewer_id = ? \
                           AND m.deleted_at IS NULL AND m.live_companion_of IS NULL \
                           AND m.taken_local_year IS NOT NULL AND m.taken_local_md IS NOT NULL \
                         GROUP BY 1, 2 \
                     ) h ON h.y = a.taken_local_year AND h.mo = a.month \
                     WHERE a.count > 0 AND a.count - COALESCE(h.hidden_count, 0) > 0 \
                     ORDER BY a.taken_local_year DESC, a.month DESC",
                )
                .bind(viewer)
                .fetch_all(&self.pool)
                .await
            }
        }
    }

    pub async fn list_scan_paths(&self) -> sqlx::Result<Vec<ScanPathRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::list_scan_paths");
        query_as::<_, ScanPathRow>(
            "SELECT id, path, missing_at FROM media WHERE deleted_at IS NULL",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 扫描开始时一次性取回全部媒体行（包含回收站），用于在内存里建 path → 行 索引，
    /// 避免逐个文件执行 `find_by_path` 查询。
    pub async fn list_all_for_scan(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::media::queries::list_all_for_scan");
        let sql = format!("SELECT {COLUMNS} FROM media");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    /// 详情页左右箭头切换的相邻可见媒体（按时间轴倒序：prev 更新、next 更旧）。
    /// 排除回收站、Live 伴生视频和该设备隐藏的媒体；按 (taken_at, id) 稳定排序。
    pub async fn neighbors(
        &self,
        row: &MediaRow,
        exclude_viewer: Option<&str>,
    ) -> sqlx::Result<(Option<MediaRow>, Option<MediaRow>)> {
        let _timing_step = crate::timing::Step::new("repository::media::queries::neighbors");
        let hidden = if exclude_viewer.is_some() {
            format!(" AND {}", not_hidden_condition("id"))
        } else {
            String::new()
        };
        // 行值比较 (taken_at, id) > (?, ?) 让部分索引走范围查找（倒序扫描索引即可满足正序排序）
        let base = format!(
            "SELECT {COLUMNS} FROM media INDEXED BY idx_media_visible_taken \
             WHERE deleted_at IS NULL AND live_companion_of IS NULL AND {{cond}}{hidden}"
        );
        let prev_sql = base.replace("{cond}", "(taken_at, id) > (?, ?)")
            + " ORDER BY taken_at ASC, id ASC LIMIT 1";
        let next_sql = base.replace("{cond}", "(taken_at, id) < (?, ?)")
            + " ORDER BY taken_at DESC, id DESC LIMIT 1";
        let mut prev = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(prev_sql.as_str()))
            .bind(row.taken_at)
            .bind(row.id);
        let mut next = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(next_sql.as_str()))
            .bind(row.taken_at)
            .bind(row.id);
        if let Some(viewer) = exclude_viewer {
            prev = prev.bind(viewer.to_string());
            next = next.bind(viewer.to_string());
        }
        Ok((
            prev.fetch_optional(&self.pool).await?,
            next.fetch_optional(&self.pool).await?,
        ))
    }

    pub async fn list_indexed_with_skipped_dirs(
        &self,
        bare_web_dirs: bool,
    ) -> sqlx::Result<Vec<IndexedSkippedRow>> {
        let _timing_step =
            crate::timing::Step::new("repository::media::queries::list_indexed_with_skipped_dirs");
        let mut sql = String::from(
            "SELECT id, path, thumb_path, proxy_path FROM media \
             WHERE lower(path) LIKE 'web/dist/%' OR lower(path) LIKE 'web/public/%' \
                OR lower(path) LIKE '%/web/dist/%' OR lower(path) LIKE '%/web/public/%'",
        );
        if bare_web_dirs {
            // 媒体目录本身就是 web/ 时，库里存的是 dist/... 或 public/...
            sql.push_str(
                " OR lower(path) LIKE 'dist/%' OR lower(path) LIKE 'public/%' \
                 OR lower(path) = 'dist' OR lower(path) = 'public'",
            );
        }
        query_as::<_, IndexedSkippedRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }
}
