//! 合集、标签、自动合集、自动打标、设备隐藏相关结构。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::media::MediaItem;

// ---------- 合集 / 标签 ----------

/// 标签的简短形式（挂在媒体上、或作为打标请求的参数）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagRef {
    pub dimension: String,
    pub value: String,
}

/// 标签（带 id，对后台暴露）
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TagBrief {
    pub id: i64,
    #[ts(type = "\"location\" | \"subject\" | \"person\" | \"event\"")]
    pub dimension: String,
    pub value: String,
}

/// 标签管理列表项：标签 + 关联媒体数
#[derive(Debug, Clone, Serialize, sqlx::FromRow, TS)]
#[ts(export)]
pub struct TagWithCount {
    pub id: i64,
    #[ts(type = "\"location\" | \"subject\" | \"person\" | \"event\"")]
    pub dimension: String,
    pub value: String,
    pub count: i64,
    /// 是否系统自动创建/管理的标签（后台显示"自动"标记）
    pub auto: bool,
}

/// 浏览者首页的合集入口卡片
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CollectionSummary {
    #[ts(type = "\"location\" | \"subject\" | \"person\" | \"event\"")]
    pub dimension: String,
    /// 对浏览者只暴露 value（如"客厅""小猫"），不出现 dimension 这个整理概念
    pub value: String,
    pub description: String,
    pub count: i64,
    /// 封面：有置顶图用第一张置顶图，否则自动用合集里最新的一张
    pub cover: Option<MediaItem>,
}

/// 浏览者看到的合集小专题页
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CollectionDetail {
    #[ts(type = "\"location\" | \"subject\" | \"person\" | \"event\"")]
    pub dimension: String,
    pub value: String,
    pub description: String,
    /// 合集里媒体总数
    pub total: i64,
    pub cover: Option<MediaItem>,
    /// 置顶的 0~3 张（按置顶顺序；已不属于这个合集的会被自动过滤掉）
    pub pinned: Vec<MediaItem>,
}

/// 整理者后台看到的合集编辑数据
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminCollectionDetail {
    #[ts(type = "\"location\" | \"subject\" | \"person\" | \"event\"")]
    pub dimension: String,
    pub value: String,
    pub description: String,
    pub total: i64,
    /// 校验并去重后的置顶 id（顺序即置顶顺序）
    pub pinned_ids: Vec<i64>,
    pub pinned: Vec<MediaItem>,
}

/// 待整理队列里的一个媒体：媒体信息 + 当前标签
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminQueueItem {
    #[serde(flatten)]
    pub item: MediaItem,
    pub reviewed: bool,
    pub tags: Vec<TagBrief>,
}

/// 待整理队列按拍摄日期（本地）分组
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QueueDay {
    /// "YYYY-MM-DD"
    pub date: String,
    pub year: i64,
    /// "MM-DD"
    pub md: String,
    pub items: Vec<AdminQueueItem>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub dimension: String,
    pub value: String,
}

/// 批量打标请求：给 media_ids 加 add 里的标签、去掉 remove 里的标签
#[derive(Debug, Deserialize)]
pub struct BatchTagRequest {
    pub media_ids: Vec<i64>,
    #[serde(default)]
    pub add: Vec<TagRef>,
    #[serde(default)]
    pub remove: Vec<TagRef>,
    /// 省略时：有 add 就默认标为已整理（true），否则不动
    #[serde(default)]
    pub mark_reviewed: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BatchTagResponse {
    pub media_count: usize,
    /// 实际新增的 媒体-标签 关联数（已存在的不重复计）
    pub added: usize,
    /// 实际删除的关联数
    pub removed: usize,
    /// 本次涉及到的标签（add 里的，不存在的已自动创建）
    pub tags: Vec<TagBrief>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCollectionRequest {
    pub description: String,
    pub pinned_media_ids: Vec<i64>,
}

/// POST /api/admin/tags/merge：把 from 标签合并进 into 标签（同维度）。
#[derive(Debug, Deserialize)]
pub struct MergeTagsRequest {
    pub from_id: i64,
    pub into_id: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MergeTagsResponse {
    /// 迁入目标标签的新关联数
    pub moved: usize,
    /// 因为目标标签本来就有而合并掉的关联数
    pub deduped: usize,
    /// 合并后的目标标签
    pub into: TagBrief,
}

// ---------- 设备维度隐藏 ----------

/// POST /api/hide：浏览者把一张媒体"不再显示"（按设备维度，不删原文件）。
#[derive(Debug, Deserialize)]
pub struct HideRequest {
    pub media_id: i64,
    /// duplicate（重复）| ugly（不好看）| private（不想让某人看到）
    pub reason: String,
}

/// 后台"被隐藏"列表里的一条记录。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HiddenItem {
    pub viewer_id: String,
    pub hidden_at: i64,
    pub media: MediaItem,
}

/// 按原因分组的一组隐藏记录。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct HiddenGroup {
    #[ts(type = "\"duplicate\" | \"ugly\" | \"private\"")]
    pub reason: String,
    pub items: Vec<HiddenItem>,
}

// ---------- 自动合集 ----------

/// 浏览者看到的自动合集卡片。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AutoCollectionSummary {
    pub id: i64,
    /// location_month | event
    pub kind: String,
    pub label: String,
    pub description: String,
    pub count: i64,
    pub cover: Option<MediaItem>,
    /// 整理者是否把这个自动合集"固定"了
    pub pinned: bool,
}

/// 浏览者点进自动合集后看到的全部内容（按时间倒序）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AutoCollectionDetail {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub description: String,
    pub count: i64,
    pub cover: Option<MediaItem>,
    pub pinned: bool,
    pub items: Vec<MediaItem>,
}

/// 后台自动合集管理项（含被忽略的）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AdminAutoCollection {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub description: String,
    pub count: i64,
    pub pinned: bool,
    pub ignored: bool,
    pub cover: Option<MediaItem>,
}

/// 固定 / 忽略 的开关请求体。
#[derive(Debug, Deserialize)]
pub struct FlagBody {
    pub value: bool,
}

// ---------- 自动打标 / 地点映射 ----------

fn default_place_radius() -> f64 {
    200.0
}

/// 本地坐标映射表（data/places.json）里的一条地点：
/// `{"name":"家","lat":31.2304,"lon":121.4737,"radius_m":200}`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default = "default_place_radius")]
    pub radius_m: f64,
}

/// 给前端看的地点（和 Place 同构，单独列出表示这是输出结构）
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlaceView {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub radius_m: f64,
}

impl From<&Place> for PlaceView {
    fn from(p: &Place) -> Self {
        Self {
            name: p.name.clone(),
            lat: p.lat,
            lon: p.lon,
            radius_m: p.radius_m,
        }
    }
}

/// 自动打标任务状态快照（和 ScanStatus 同思路，前端轮询显示进度）。
#[derive(Debug, Clone, Serialize, Default, TS)]
#[ts(export)]
pub struct AutoTagStatus {
    pub running: bool,
    /// 本次任务怎么触发的："manual"（后台点按钮）/ "scan"（扫描完成后自动衔接）
    pub trigger: Option<String>,
    pub total: usize,
    pub processed: usize,
    /// 本次新增了地点标签关联的媒体数
    pub tagged: usize,
    /// 本次识别并同步的事件簇数量（同天同地点 ≥3 张）
    pub events: usize,
    pub skipped: usize,
    pub failed: usize,
    /// 当前正在处理的媒体（相对媒体目录）
    pub current: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub last_error: Option<String>,
}

/// GET /api/admin/auto-tag：任务状态 + 当前地点映射表内容（读磁盘，改了 file 不用重启）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AutoTagOverview {
    #[serde(flatten)]
    pub status: AutoTagStatus,
    /// 地点映射表路径（data_dir/places.json）
    pub places_file: String,
    pub places: Vec<PlaceView>,
    /// 地点映射表解析失败时的原因（文件不存在不算错，places 为空）
    pub places_error: Option<String>,
}

/// 从照片 GPS 聚类出来的"候选地点"（后台命名后写入 places.json）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlaceCandidate {
    /// 稳定键（基于四舍五入后的坐标）
    pub key: String,
    pub lat: f64,
    pub lon: f64,
    /// 建议匹配半径（米）
    pub radius_m: f64,
    pub count: usize,
    pub first_taken_at: i64,
    pub last_taken_at: i64,
    /// 最多 3 张代表照片
    pub sample_media_ids: Vec<i64>,
    /// 已经和现有 places.json 里的某个地点匹配上时给出名字
    pub existing_place: Option<String>,
}

/// PUT /api/admin/places：整表保存地点映射表。
#[derive(Debug, Deserialize)]
pub struct SavePlacesRequest {
    #[serde(default)]
    pub places: Vec<Place>,
}

/// POST /api/admin/auto-tag/clear 的结果
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ClearAutoTagsResponse {
    pub removed_links: u64,
    pub removed_media_records: u64,
    pub removed_tags: usize,
}
