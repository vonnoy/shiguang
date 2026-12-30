//! 媒体实体与媒体浏览相关结构。

use serde::Serialize;
use ts_rs::TS;

use super::post::PostRef;

/// media 表的一行（数据层 → 业务层）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MediaRow {
    pub id: i64,
    pub path: String,
    pub kind: String,
    pub taken_at: i64,
    pub taken_at_source: String,
    /// 拍摄时间的服务器本地月-日，如 "12-14"（"那年今日"索引用）
    pub taken_local_md: Option<String>,
    /// 拍摄时间的服务器本地年份（"那年今日"索引用）
    pub taken_local_year: Option<i64>,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub file_size: i64,
    pub mtime: i64,
    pub thumb_path: Option<String>,
    pub reviewed: i64,
    pub created_at: i64,
    /// 浏览器显示代理缓存（相对 data_dir），NULL 表示不需要或还没生成
    pub proxy_path: Option<String>,
    /// 视频/音频编码（ffprobe codec_name），判断浏览器能否直接播
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// Live Photo 的伴生视频指向主照片 id；普通媒体为 None
    pub live_companion_of: Option<i64>,
    /// Android Motion Photo 提取出的实况视频（相对 data_dir）
    pub live_video_path: Option<String>,
    /// 照片是否检查过内嵌实况视频（0/1）
    pub live_checked: i64,
    /// 回收站软删时间；None = 正常
    pub deleted_at: Option<i64>,
    /// 原文件在回收站里的相对路径（相对 data_dir）
    pub trash_path: Option<String>,
    /// 巡检发现磁盘上找不到文件的时间
    pub missing_at: Option<i64>,
    /// 文件内容 SHA-256（十六进制），用于重复检测与秒传
    pub content_hash: Option<String>,
    /// 照片感知哈希（dHash 16 位十六进制），用于相似照片检测
    pub perceptual_hash: Option<String>,
}

/// 时间轴列表里的一个卡片（对前端暴露）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MediaItem {
    pub id: i64,
    #[ts(type = "\"photo\" | \"video\"")]
    pub kind: String,
    /// 拍摄时间（UTC Unix 秒）
    pub taken_at: i64,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// 缩略图地址（以 /api 开头的相对路径，前端拼 API_BASE）；还没生成好时为 null
    pub thumb_url: Option<String>,
    /// 原文件地址（支持 HTTP Range，视频靠它拖进度条）
    pub file_url: String,
    /// 浏览器可直接显示的地址（HEIC/HEVC 等自动返回缓存代理）；详情/播放器优先用它
    pub view_url: String,
    /// ready = 可直接显示；pending = 需要生成代理（调 POST /api/media/{id}/prepare 并轮询）
    pub view_state: String,
}

impl From<MediaRow> for MediaItem {
    fn from(row: MediaRow) -> Self {
        // URL 版本号：id 可能因为重建数据库/清理数据被新文件复用，而缩略图和代理缓存
        // 有 max-age；把创建时间 + 文件 mtime + 大小放进查询参数，避免浏览器/手机缓存
        // 把旧媒体当成新 id 的图片显示（“手机和电脑看到的是两张不同的照片”）。
        let v = format!("{}-{}-{}", row.created_at, row.mtime, row.file_size);
        let thumb_url = row
            .thumb_path
            .as_ref()
            .map(|_| format!("/api/media/{}/thumb?v={v}", row.id));
        let file_url = format!("/api/media/{}/file?v={v}", row.id);
        let needs_proxy = crate::service::proxy::needs_proxy(&row);
        let view_state = if needs_proxy {
            if crate::service::proxy::is_current_proxy(&row) {
                "ready"
            } else {
                "pending"
            }
        } else {
            "ready"
        };
        // 需要代理的媒体在 URL 里带代理方案版本 `pv=`：代理重新生成/升级时 URL 变化，
        // 浏览器不会继续用旧代理的 HTTP 缓存（表现为重新打开视频仍黑屏）。
        let view_url = if needs_proxy {
            format!(
                "/api/media/{}/view?v={v}&pv={}",
                row.id,
                crate::service::proxy::PROXY_SCHEME_VERSION
            )
        } else {
            format!("/api/media/{}/view?v={v}", row.id)
        };
        Self {
            id: row.id,
            kind: row.kind,
            taken_at: row.taken_at,
            duration_ms: row.duration_ms,
            width: row.width,
            height: row.height,
            thumb_url,
            file_url,
            view_url,
            view_state: view_state.to_string(),
        }
    }
}

/// 媒体详情：卡片字段 + 入库信息 + 所属帖子。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MediaDetail {
    #[serde(flatten)]
    pub item: MediaItem,
    /// 相对媒体目录的路径（用 / 分隔）
    pub path: String,
    pub file_size: i64,
    /// taken_at 来源：exif / video_meta / mtime
    pub taken_at_source: String,
    /// 这张媒体出现在哪些已发布帖子里（可点回帖子）
    pub posts: Vec<PostRef>,
    /// Live Photo 的伴生视频（仅照片有；前端可在照片上覆盖播放"实况"）
    pub live_video: Option<MediaItem>,
}

impl MediaDetail {
    pub fn new(row: MediaRow, posts: Vec<PostRef>, live_video: Option<MediaItem>) -> Self {
        let path = row.path.clone();
        let file_size = row.file_size;
        let taken_at_source = row.taken_at_source.clone();
        Self {
            item: MediaItem::from(row),
            path,
            file_size,
            taken_at_source,
            posts,
            live_video,
        }
    }
}

/// 媒体详情左右切换用的相邻媒体（prev = 时间轴上更新的一张，next = 更旧的一张）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MediaNeighbors {
    pub prev: Option<MediaItem>,
    pub next: Option<MediaItem>,
}

/// 时间轴归档（年 → 月 → 媒体数量，按该设备隐藏过滤）
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ArchiveMonth {
    /// "01" ~ "12"
    pub month: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ArchiveYear {
    pub year: i64,
    pub count: i64,
    pub months: Vec<ArchiveMonth>,
}
