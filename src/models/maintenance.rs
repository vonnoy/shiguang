//! 回收站 / 数据巡检 / 健康概览 / 备份 / 重复与相似照片相关结构。

use serde::Serialize;
use ts_rs::TS;

use super::media::MediaItem;

/// 回收站里的一条（只列主媒体，Live Photo 伴生视频跟着主照片走）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TrashItem {
    #[serde(flatten)]
    pub media: MediaItem,
    /// 原相对路径（相对媒体目录）
    pub path: String,
    pub deleted_at: i64,
    /// 还剩几天自动彻底删除（0 = 即将清理）
    pub days_left: i64,
    /// 回收站里的原文件是否还在（能恢复文件）
    pub has_file: bool,
}

/// 巡检发现的缺失文件条目。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MissingItem {
    #[serde(flatten)]
    pub media: MediaItem,
    pub path: String,
    pub missing_at: i64,
}

/// GET /api/admin/health：后台「数据」页的概览数字。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HealthOverview {
    /// 正常媒体数（排除回收站与 Live 伴生视频）
    pub total: i64,
    /// 库里有、磁盘上找不到的
    pub missing: i64,
    /// 还没有缩略图的
    pub no_thumb: i64,
    /// 还没被自动打标处理过的（新入库 / 老数据）
    pub pending_auto_tag: i64,
    pub trash_count: i64,
    /// 整个数据目录占用（字节）
    pub data_dir_bytes: u64,
    /// 主数据库文件大小（字节，不含 WAL）
    pub db_bytes: u64,
    /// WAL 日志文件大小（字节）；长期不截断会明显膨胀
    pub wal_bytes: u64,
    pub trash_bytes: u64,
    pub proxies_bytes: u64,
    pub proxy_max_bytes: u64,
    pub backups_bytes: u64,
    pub backups_count: usize,
    pub disk_free_bytes: u64,
    pub places_count: usize,
    /// 回收站保留天数
    pub trash_days: i64,
    /// 局域网可访问地址（HTTP/HTTPS），用于后台访问二维码
    pub lan_urls: Vec<String>,
    /// 程序版本（Cargo.toml 的 version）
    pub version: String,
    /// 构建时的 git 短哈希（脏工作区带 `-dirty`，无 git 时为 `unknown`）
    pub git_sha: String,
    /// 构建时间（Unix 秒）
    pub build_epoch: u64,
}

/// 内容相同的媒体分组（按 content_hash）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DuplicateGroup {
    pub hash: String,
    pub count: usize,
    pub size: i64,
    pub items: Vec<MediaItem>,
}

/// 本机备份文件信息。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BackupFileInfo {
    pub name: String,
    pub size: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SimilarGroup {
    /// 相似组标识（取第一张的 perceptual_hash）
    pub hash: String,
    pub count: usize,
    pub items: Vec<MediaItem>,
}
