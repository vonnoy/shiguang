//! 首页聚合相关结构。

use serde::Serialize;
use ts_rs::TS;

use super::collection::{AutoCollectionSummary, CollectionSummary};
use super::media::MediaItem;
use super::post::PostCard;

/// 首页顶部"今天 / 最近"区块。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TodaySection {
    /// "today" = 今天拍摄的；"recent" = 今天还没有，退到最近有内容的那一天；"empty" = 库里没东西
    #[ts(type = "\"today\" | \"recent\" | \"empty\"")]
    pub mode: String,
    /// 这批媒体所属的本地日期 "YYYY-MM-DD"；mode 为 empty 时是 null
    pub date: Option<String>,
    pub items: Vec<MediaItem>,
}

/// "那年今日"里某一年的一组：媒体 + 往年今天发布的帖子。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct OnThisDayGroup {
    pub year: i64,
    /// 那一年这一天媒体 + 帖子的总条数（items / posts 只是截取前几条）
    pub total: i64,
    pub items: Vec<MediaItem>,
    /// 那年今天发布的帖子（按 published_at 本地月日匹配）
    pub posts: Vec<PostCard>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct IngestSource {
    /// 文件所在子目录（相对媒体目录）；直接在媒体目录根下的文件叫"根目录"
    pub name: String,
    pub count: i64,
}

/// 新入库横幅："今天新增 count 张，来自 sources"。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct IngestBanner {
    pub count: i64,
    /// 按条数从多到少，最多 3 个来源
    pub sources: Vec<IngestSource>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HomeOverview {
    pub today: TodaySection,
    pub on_this_day: Vec<OnThisDayGroup>,
    pub ingest: IngestBanner,
    /// 服务器本地"今天"，"YYYY-MM-DD"（前端用来显示"那年今日"的月日）
    pub today_date: String,
    /// 首页的合集入口（只有 ≥1 张媒体的标签才成为合集）
    pub collections: Vec<CollectionSummary>,
    /// 系统自动生成的合集（同月同地点 / 事件簇），排在手动合集之后展示
    pub auto_collections: Vec<AutoCollectionSummary>,
}
