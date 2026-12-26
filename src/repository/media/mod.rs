//! media 表的增删改查（查询类在 queries 子模块）。

use sqlx::{SqlitePool, query_as, query_scalar};

use crate::models::MediaRow;
use crate::repository::visible_media_condition;

mod queries;

pub(crate) const COLUMNS: &str = "id, path, kind, taken_at, taken_at_source, taken_local_md, taken_local_year, \
                       duration_ms, width, height, file_size, mtime, thumb_path, reviewed, created_at, \
                       proxy_path, video_codec, audio_codec, live_companion_of, live_video_path, live_checked, \
                       deleted_at, trash_path, missing_at, content_hash, perceptual_hash";

/// 扫描器解析出来的待入库元数据。
#[derive(Debug, Clone)]
pub struct NewMedia {
    pub path: String,
    pub kind: String,
    pub taken_at: i64,
    pub taken_at_source: String,
    /// 拍摄时间换算成服务器本地月-日 "MM-DD"（"那年今日"索引）
    pub taken_local_md: String,
    /// 拍摄时间换算成服务器本地年份（"那年今日"索引）
    pub taken_local_year: i64,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub file_size: i64,
    pub mtime: i64,
    /// EXIF GPS 坐标（没有为 None）；入库时 gps_checked 一并置 1
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    /// 视频/音频编码（ffprobe），照片为 None
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// 文件内容 SHA-256（十六进制）
    pub content_hash: Option<String>,
    /// 照片感知哈希（dHash 十六进制，可为空）
    pub perceptual_hash: Option<String>,
}

// ---------- 首页聚合查询 ----------

/// 时间轴年/月跳转用的归档计数（本地拍摄年 + 月），排除该设备隐藏 / 回收站 / 伴生视频。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ArchiveCountRow {
    pub year: i64,
    /// "01" ~ "12"
    pub month: String,
    pub count: i64,
}

/// 扫描巡检用：数据库里所有未删除媒体的路径与缺失标记。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ScanPathRow {
    pub id: i64,
    pub path: String,
    pub missing_at: Option<i64>,
}

/// 已经入库但位于 web/dist 或 web/public 的媒体行（扫描时清理用）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct IndexedSkippedRow {
    pub id: i64,
    pub path: String,
    pub thumb_path: Option<String>,
    pub proxy_path: Option<String>,
}

#[derive(Clone)]
pub struct MediaRepository {
    pool: SqlitePool,
}

impl MediaRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 扫描器用：按路径找（包含回收站里的行——避免同路径重新入库时撞 UNIQUE）。
    pub async fn find_by_path(&self, path: &str) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::find_by_path");
        let sql = format!("SELECT {COLUMNS} FROM media WHERE path = ?");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(path)
            .fetch_optional(&self.pool)
            .await
    }

    /// 按 id 取「正常可见」的媒体（不在回收站、不是伴生视频）。详情/文件/缩略图等接口用。
    pub async fn get_by_id(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::get_by_id");
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE id = ? AND {}",
            visible_media_condition("")
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 按 id 取未删除的媒体（允许是 Live Photo 伴生视频；view/prepare 接口用）。
    pub async fn get_by_id_visible(&self, id: i64) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::get_by_id_visible");
        let sql = format!("SELECT {COLUMNS} FROM media WHERE id = ? AND deleted_at IS NULL");
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// 插入一条新媒体，返回自增 id。
    pub async fn insert(&self, m: &NewMedia) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::media::insert");
        let sql = "INSERT INTO media \
                   (path, kind, taken_at, taken_at_source, taken_local_md, taken_local_year, \
                    duration_ms, width, height, file_size, mtime, thumb_path, reviewed, created_at, \
                    gps_lat, gps_lon, gps_checked, video_codec, audio_codec, content_hash, perceptual_hash) \
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 0, ?, ?, ?, 1, ?, ?, ?, ?) \
                   RETURNING id";
        query_scalar::<_, i64>(sql)
            .bind(&m.path)
            .bind(&m.kind)
            .bind(m.taken_at)
            .bind(&m.taken_at_source)
            .bind(&m.taken_local_md)
            .bind(m.taken_local_year)
            .bind(m.duration_ms)
            .bind(m.width)
            .bind(m.height)
            .bind(m.file_size)
            .bind(m.mtime)
            .bind(chrono::Utc::now().timestamp())
            .bind(m.gps_lat)
            .bind(m.gps_lon)
            .bind(&m.video_codec)
            .bind(&m.audio_codec)
            .bind(&m.content_hash)
            .bind(&m.perceptual_hash)
            .fetch_one(&self.pool)
            .await
    }

    /// 文件变了（大小/mtime 不同）时刷新元数据；thumb_path 清空，由调用方重新生成。
    /// 代理缓存作废、回收站标记清掉（原路径上出现了新文件时当作重新入库）。
    pub async fn update_meta(
        &self,
        id: i64,
        m: &NewMedia,
        thumb_path: Option<&str>,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::update_meta");
        let sql = "UPDATE media SET kind = ?, taken_at = ?, taken_at_source = ?, taken_local_md = ?, \
                   taken_local_year = ?, duration_ms = ?, width = ?, height = ?, file_size = ?, \
                   mtime = ?, thumb_path = ?, gps_lat = ?, gps_lon = ?, gps_checked = 1, \
                   video_codec = ?, audio_codec = ?, content_hash = ?, perceptual_hash = ?, proxy_path = NULL, live_video_path = NULL, live_checked = 0, \
                   deleted_at = NULL, trash_path = NULL \
                   WHERE id = ?";
        sqlx::query(sql)
            .bind(&m.kind)
            .bind(m.taken_at)
            .bind(&m.taken_at_source)
            .bind(&m.taken_local_md)
            .bind(m.taken_local_year)
            .bind(m.duration_ms)
            .bind(m.width)
            .bind(m.height)
            .bind(m.file_size)
            .bind(m.mtime)
            .bind(thumb_path)
            .bind(m.gps_lat)
            .bind(m.gps_lon)
            .bind(&m.video_codec)
            .bind(&m.audio_codec)
            .bind(&m.content_hash)
            .bind(&m.perceptual_hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 自动打标补读 GPS 后写回（同时把 gps_checked 置 1，表示"读过但可能没有 GPS"）。
    pub async fn set_gps(&self, id: i64, lat: Option<f64>, lon: Option<f64>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_gps");
        sqlx::query("UPDATE media SET gps_lat = ?, gps_lon = ?, gps_checked = 1 WHERE id = ?")
            .bind(lat)
            .bind(lon)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 重新定位缺失媒体：同一 id 改指向新路径并刷新元数据，保留标签/帖子关联。
    pub async fn relocate_meta(
        &self,
        id: i64,
        m: &NewMedia,
        thumb_path: Option<&str>,
    ) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::relocate_meta");
        let sql = "UPDATE media SET path = ?, kind = ?, taken_at = ?, taken_at_source = ?, taken_local_md = ?, \
                   taken_local_year = ?, duration_ms = ?, width = ?, height = ?, file_size = ?, \
                   mtime = ?, thumb_path = ?, gps_lat = ?, gps_lon = ?, gps_checked = 1, \
                   video_codec = ?, audio_codec = ?, content_hash = ?, perceptual_hash = ?, \
                   proxy_path = NULL, live_video_path = NULL, live_checked = 0, \
                   deleted_at = NULL, trash_path = NULL, missing_at = NULL \
                   WHERE id = ?";
        sqlx::query(sql)
            .bind(&m.path)
            .bind(&m.kind)
            .bind(m.taken_at)
            .bind(&m.taken_at_source)
            .bind(&m.taken_local_md)
            .bind(m.taken_local_year)
            .bind(m.duration_ms)
            .bind(m.width)
            .bind(m.height)
            .bind(m.file_size)
            .bind(m.mtime)
            .bind(thumb_path)
            .bind(m.gps_lat)
            .bind(m.gps_lon)
            .bind(&m.video_codec)
            .bind(&m.audio_codec)
            .bind(&m.content_hash)
            .bind(&m.perceptual_hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 按内容哈希找一条缺失（磁盘上找不到）的媒体，用于扫描时自动重新定位。
    pub async fn find_missing_by_hash(&self, hash: &str) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::find_missing_by_hash");
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE content_hash = ? AND missing_at IS NOT NULL \
             AND deleted_at IS NULL AND live_companion_of IS NULL ORDER BY id ASC LIMIT 1"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(hash)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn set_perceptual_hash(&self, id: i64, hash: Option<&str>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_perceptual_hash");
        sqlx::query("UPDATE media SET perceptual_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 可见媒体文件总大小（容量配额用）。
    pub async fn total_file_size(&self) -> sqlx::Result<i64> {
        let _timing_step = crate::timing::Step::new("repository::media::total_file_size");
        query_scalar(
            "SELECT COALESCE(SUM(file_size), 0) FROM media \
             WHERE deleted_at IS NULL AND live_companion_of IS NULL",
        )
        .fetch_one(&self.pool)
        .await
    }

    /// 计算相似照片用的候选：未删除、带感知哈希的照片。
    pub async fn list_photo_hashes(&self) -> sqlx::Result<Vec<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::list_photo_hashes");
        let sql = format!(
            "SELECT {COLUMNS} FROM media \
             WHERE kind = 'photo' AND perceptual_hash IS NOT NULL \
               AND deleted_at IS NULL AND live_companion_of IS NULL \
             ORDER BY taken_at DESC, id DESC"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .fetch_all(&self.pool)
            .await
    }

    /// 只补写内容哈希（老库升级后首次扫描/跳过时补算）。
    pub async fn set_content_hash(&self, id: i64, hash: &str) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_content_hash");
        sqlx::query("UPDATE media SET content_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 按内容哈希找一条未删除的普通媒体（重复检测/秒传用）。
    pub async fn find_by_hash(&self, hash: &str) -> sqlx::Result<Option<MediaRow>> {
        let _timing_step = crate::timing::Step::new("repository::media::find_by_hash");
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE content_hash = ? \
             AND deleted_at IS NULL AND live_companion_of IS NULL \
             ORDER BY id ASC LIMIT 1"
        );
        query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(hash)
            .fetch_optional(&self.pool)
            .await
    }

    /// 找出所有重复内容分组（同 hash 至少两条可见媒体），按体积从大到小。
    /// 只查两次：先取重复 hash，再一次性取回这些 hash 的全部行并按 hash 分组。
    pub async fn duplicate_groups(&self) -> sqlx::Result<Vec<(String, Vec<MediaRow>)>> {
        let _timing_step = crate::timing::Step::new("repository::media::duplicate_groups");
        let hashes: Vec<String> = query_scalar(
            "SELECT content_hash FROM media \
             WHERE content_hash IS NOT NULL AND deleted_at IS NULL AND live_companion_of IS NULL \
             GROUP BY content_hash HAVING COUNT(*) > 1 \
             ORDER BY MAX(file_size) DESC, content_hash ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT {COLUMNS} FROM media WHERE content_hash IN ({}) \
             AND deleted_at IS NULL AND live_companion_of IS NULL \
             ORDER BY taken_at ASC, id ASC",
            crate::repository::tag::placeholders(hashes.len())
        );
        let mut q = query_as::<_, MediaRow>(sqlx::AssertSqlSafe(sql.as_str()));
        for hash in &hashes {
            q = q.bind(hash);
        }
        let rows = q.fetch_all(&self.pool).await?;
        let mut by_hash: std::collections::HashMap<String, Vec<MediaRow>> =
            std::collections::HashMap::new();
        for row in rows {
            if let Some(hash) = row.content_hash.clone() {
                by_hash.entry(hash).or_default().push(row);
            }
        }
        Ok(hashes
            .into_iter()
            .filter_map(|hash| by_hash.remove(&hash).map(|rows| (hash, rows)))
            .filter(|(_, rows)| rows.len() > 1)
            .collect())
    }

    pub async fn set_thumb_path(&self, id: i64, thumb_path: Option<&str>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_thumb_path");
        sqlx::query("UPDATE media SET thumb_path = ? WHERE id = ?")
            .bind(thumb_path)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 记录/清空浏览器显示代理缓存路径。
    pub async fn set_proxy_path(&self, id: i64, proxy_path: Option<&str>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_proxy_path");
        sqlx::query("UPDATE media SET proxy_path = ? WHERE id = ?")
            .bind(proxy_path)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 巡检标记/清除缺失文件（None = 文件在）。
    pub async fn set_missing_at(&self, id: i64, missing_at: Option<i64>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_missing_at");
        sqlx::query("UPDATE media SET missing_at = ? WHERE id = ?")
            .bind(missing_at)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 记录 Android Motion Photo 提取出的实况视频路径，并标记已检查。
    pub async fn set_live_video(&self, id: i64, live_video_path: Option<&str>) -> sqlx::Result<()> {
        let _timing_step = crate::timing::Step::new("repository::media::set_live_video");
        sqlx::query("UPDATE media SET live_video_path = ?, live_checked = 1 WHERE id = ?")
            .bind(live_video_path)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
