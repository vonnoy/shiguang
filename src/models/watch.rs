//! 一起看（同步放映房间）相关结构。
//!
//! 播放语义：`position_ms` 是 `server_ts`（服务器 Unix 毫秒）时刻的播放位置；
//! `playing = true` 时任意时刻的位置 = `position_ms + (now - server_ts)`。
//! 客户端收到每次状态广播时用 `server_now` 校准本地钟差，再据此外推进度。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::post::TvItem;

/// 房间的权威播放状态快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlaybackState {
    /// 当前播放条目在片单里的下标
    pub index: usize,
    /// 是否正在播放（照片到时长自动翻页 / 视频正常播放）
    pub playing: bool,
    /// `server_ts` 时刻的播放位置（毫秒）
    pub position_ms: i64,
    /// 该状态生效的服务器时间（Unix 毫秒）
    pub server_ts: i64,
}

/// POST /api/watch/rooms 的请求体。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct WatchCreateRequest {
    /// TV 片单来源：auto / on_this_day / featured / collections（缺省 auto）
    #[serde(default)]
    pub source: String,
}

/// POST /api/watch/rooms 的响应：只有创建者能拿到 `control_key`。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct WatchCreateResponse {
    /// 6 位数字房间码
    pub code: String,
    /// 控制密钥：放入邀请链接的 `#k=` 片段，只有电视创建者与扫码的手机持有
    pub control_key: String,
    pub state: PlaybackState,
    pub playlist: Vec<TvItem>,
    /// 当前服务器时间（Unix 毫秒）
    pub server_now: i64,
    /// 服务器检测到的局域网访问地址（供首页用 localhost 打开电视时生成手机可访问的二维码）
    pub lan_urls: Vec<String>,
}

/// GET /api/watch/rooms/{code} 的响应（不含控制密钥）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct WatchRoomInfo {
    pub code: String,
    pub state: PlaybackState,
    pub playlist: Vec<TvItem>,
    pub server_now: i64,
    /// 当前已连接设备数（电视 + 手机会员）
    pub connected: usize,
}

/// 遥控器可执行的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WatchAction {
    Next,
    Prev,
    Play,
    Pause,
    Seek,
    Select,
}

/// 客户端 → 服务端（WebSocket 文本帧，内部标签 `type`）。
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum WatchClientMessage {
    /// 控制指令（仅持有控制密钥的连接允许；其余连接会收到 error）
    Cmd {
        action: WatchAction,
        #[ts(optional)]
        index: Option<usize>,
        #[ts(optional)]
        position_ms: Option<i64>,
    },
    /// 请求一帧最新状态（断线重连后对齐用）
    Sync,
}

/// 服务端 → 客户端（WebSocket 文本帧，内部标签 `type`）。
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum WatchServerMessage {
    /// 加入成功后第一帧：角色（control / follow）、完整片单与当前状态
    Init {
        code: String,
        role: String,
        state: PlaybackState,
        playlist: Vec<TvItem>,
        server_now: i64,
    },
    /// 状态变化广播（遥控指令 / 自动翻页）
    State {
        state: PlaybackState,
        server_now: i64,
    },
    /// 错误提示（指令被拒绝 / 消息格式错误 / 房间已满）
    Error { message: String },
}
