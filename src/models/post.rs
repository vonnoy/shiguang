//! 帖子 / 混合流 / 搜索结果 / TV 片单相关结构。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::collection::{AutoCollectionSummary, CollectionSummary};
use super::media::MediaItem;

/// 指向一篇已发布帖子的简短引用（媒体卡片角标、媒体详情页用）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PostRef {
    pub id: i64,
    pub title: String,
}

/// 混合流里的一张媒体卡片：媒体本身 + 它出现在哪些已发布帖子里。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FeedMedia {
    #[serde(flatten)]
    pub item: MediaItem,
    pub posts: Vec<PostRef>,
}

/// 帖子卡片（混合流 / 那年今日 / 合集外用）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PostCard {
    pub id: i64,
    pub title: String,
    /// 正文摘要（压成一行后截前 ~90 字）
    pub excerpt: String,
    pub cover: Option<MediaItem>,
    pub media_count: i64,
    /// 帖子里媒体的最早/最晚拍摄时间（前端生成"拍摄于 X 年 X 月"）
    pub taken_from: Option<i64>,
    pub taken_to: Option<i64>,
    pub published_at: i64,
    pub featured: bool,
    /// 归并排序用的有效时间：普通帖 = published_at；精选帖每 3 天刷新一次
    pub sort_ts: i64,
}

/// 混合流的一行：媒体或帖子（用 JSON 字段 type: "media" | "post" 区分）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedItem {
    Media(FeedMedia),
    Post(PostCard),
}

/// 帖子详情（浏览者只看到已发布的）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PostDetail {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub published_at: i64,
    pub featured: bool,
    pub cover_media_id: Option<i64>,
    pub taken_from: Option<i64>,
    pub taken_to: Option<i64>,
    /// 按帖子内顺序（post_media.position）排列
    pub media: Vec<MediaItem>,
}

/// 后台帖子列表项。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminPostSummary {
    pub id: i64,
    pub title: String,
    #[ts(type = "\"draft\" | \"published\"")]
    pub status: String,
    pub featured: bool,
    pub published_at: Option<i64>,
    pub updated_at: i64,
    pub cover: Option<MediaItem>,
    pub media_count: i64,
    /// 帖子内媒体 id（按顺序），后台时间轴用来标"已在帖子里"
    pub media_ids: Vec<i64>,
    pub taken_from: Option<i64>,
    pub taken_to: Option<i64>,
}

/// 后台帖子编辑视图。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminPostDetail {
    pub id: i64,
    pub title: String,
    pub body: String,
    #[ts(type = "\"draft\" | \"published\"")]
    pub status: String,
    pub featured: bool,
    pub published_at: Option<i64>,
    pub cover_media_id: Option<i64>,
    pub taken_from: Option<i64>,
    pub taken_to: Option<i64>,
    pub media: Vec<MediaItem>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 新建草稿帖（可从时间轴圈好图直接带过来，也可以空草稿）。
#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    #[serde(default)]
    pub media_ids: Vec<i64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// 往已有帖子末尾追加媒体（后台时间轴"加入草稿帖"用）。
#[derive(Debug, Deserialize)]
pub struct AddPostMediaRequest {
    pub media_ids: Vec<i64>,
}

/// 保存帖子编辑（标题、正文、完整有序媒体列表、封面、精选）。
#[derive(Debug, Deserialize)]
pub struct UpdatePostRequest {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    pub media_ids: Vec<i64>,
    #[serde(default)]
    pub cover_media_id: Option<i64>,
    #[serde(default)]
    pub featured: bool,
}

/// GET /api/search 的分组结果（对外只叫"合集 / 自动整理 / 帖子"）
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SearchResponse {
    pub collections: Vec<CollectionSummary>,
    pub auto_collections: Vec<AutoCollectionSummary>,
    pub posts: Vec<PostCard>,
}

/// GET /api/tv/playlist 的一项
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TvItem {
    #[serde(flatten)]
    pub media: MediaItem,
    /// 右上/左上角说明，如 "那年今日 · 2023年" / "精选 · 标题"
    pub caption: String,
    /// on_this_day | featured | collection | latest
    pub source: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TvPlaylist {
    pub items: Vec<TvItem>,
    pub generated_at: i64,
}
