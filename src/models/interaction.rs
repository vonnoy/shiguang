//! 家庭互动（评论 / 回应 / 片单）相关结构。

use serde::Serialize;
use ts_rs::TS;

use super::media::MediaItem;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, TS)]
#[ts(export)]
pub struct FamilyComment {
    pub id: i64,
    #[ts(type = "\"post\" | \"media\"")]
    pub target_type: String,
    pub target_id: i64,
    pub author: String,
    pub body: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReactionCount {
    pub emoji: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InteractionSummary {
    pub comments: Vec<FamilyComment>,
    pub reactions: Vec<ReactionCount>,
    pub my_reactions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FamilyPick {
    #[serde(flatten)]
    pub media: MediaItem,
    pub added_by: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PickToggleResponse {
    pub picked: bool,
    pub count: usize,
}

/// GET /api/family/activity 的一项：评论 / 回应 / 加入片单。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FamilyActivityItem {
    /// comment | reaction | pick
    pub kind: String,
    /// post | media
    pub target_type: String,
    pub target_id: i64,
    /// 谁做的（评论作者 / 设备标识 / 片单添加者）
    pub actor: String,
    pub body: Option<String>,
    pub emoji: Option<String>,
    pub created_at: i64,
    /// 用于展示预览的媒体信息（帖子取封面，媒体取自身）
    pub media_id: Option<i64>,
    pub media_kind: Option<String>,
    pub thumb_url: Option<String>,
    pub view_url: Option<String>,
    pub view_state: Option<String>,
    pub target_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FamilyActivity {
    pub items: Vec<FamilyActivityItem>,
}
