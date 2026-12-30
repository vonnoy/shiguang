//! 一起看（同步放映房间）：内存房间 + 服务端权威播放时间线 + WebSocket 广播。
//!
//! 设计要点：
//! - 房间保存在进程内存（单实例架构；重启即失效，符合「客厅临时放映」定位）；
//! - 播放状态 `PlaybackState { index, playing, position_ms, server_ts }` 由服务端维护，
//!   客户端收到广播后用 `server_now` 校准钟差再外推当前位置；
//! - 服务端每 250ms tick 一次：当前条目到达时长（照片 8 秒；视频按 duration_ms）自动切下一张
//!   并广播，晚加入的设备直接从 `Init` 里的当前状态中途进入；
//! - 只有持有 `control_key` 的连接（TV 创建者 / 扫电视二维码的手机）可以发控制指令，
//!   其余连接只读跟看；
//! - 空房间保留 `WATCH_ROOM_TTL_SECS` 方便断线重连，过期后清理。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::models::{
    PlaybackState, TvItem, WatchAction, WatchCreateResponse, WatchRoomInfo, WatchServerMessage,
};
use crate::service::auth::constant_time_eq;

/// 房间码位数（6 位数字，约 100 万个组合，足以区分家里的几个房间）
pub const WATCH_CODE_LEN: usize = 6;
/// 服务端驱动 tick 间隔
pub const WATCH_TICK_MS: u64 = 250;
/// 空房间保留时长（秒）：给电视 / 手机断线重连留窗口
pub const WATCH_ROOM_TTL_SECS: u64 = 600;
/// 同时在内存里的房间上限
pub const WATCH_MAX_ROOMS: usize = 64;
/// 单房间同时在线的设备上限
pub const WATCH_MAX_CLIENTS_PER_ROOM: usize = 12;
/// 同步放映里照片的停留时长（毫秒）：与 TV 模式原有 8 秒节奏一致
pub const WATCH_PHOTO_MS: i64 = 8_000;

/// 当前服务器时间（Unix 毫秒）
pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

struct Room {
    code: String,
    control_key: String,
    playlist: Arc<Vec<TvItem>>,
    state: PlaybackState,
    tx: broadcast::Sender<WatchServerMessage>,
    clients: usize,
    empty_since: Option<Instant>,
}

impl Room {
    /// 条目的播放时长（毫秒）：照片固定 8s；视频取 duration_ms（未知则不自动翻页，等遥控切下一张）
    fn item_duration_ms(item: &TvItem) -> Option<i64> {
        if item.media.kind == "video" {
            item.media.duration_ms.filter(|d| *d > 0)
        } else {
            Some(WATCH_PHOTO_MS)
        }
    }

    /// 当前播放位置（毫秒）：按 server_ts 外推，并夹到当前条目时长内
    fn position_at(&self, now: i64) -> i64 {
        let elapsed = if self.state.playing {
            (now - self.state.server_ts).max(0)
        } else {
            0
        };
        let pos = self.state.position_ms.max(0).saturating_add(elapsed);
        match self
            .playlist
            .get(self.state.index)
            .and_then(Self::item_duration_ms)
        {
            Some(d) => pos.min(d),
            None => pos,
        }
    }

    /// 播放中且已到当前条目末尾：切到下一张（循环）。返回是否发生了切换。
    fn advance_if_due(&mut self, now: i64) -> bool {
        if !self.state.playing || self.playlist.is_empty() {
            return false;
        }
        let Some(dur) = self
            .playlist
            .get(self.state.index)
            .and_then(Self::item_duration_ms)
        else {
            return false;
        };
        let elapsed = (now - self.state.server_ts).max(0);
        let pos = self.state.position_ms.max(0).saturating_add(elapsed);
        if pos < dur {
            return false;
        }
        // 用循环兜住极端情况（很短的条目 / 服务卡顿很久后一次跨过多张）
        let mut remaining = pos - dur;
        let mut index = self.state.index;
        loop {
            index = (index + 1) % self.playlist.len();
            match Self::item_duration_ms(&self.playlist[index]) {
                Some(d) if remaining >= d => remaining -= d,
                _ => break,
            }
        }
        self.state = PlaybackState {
            index,
            playing: true,
            position_ms: remaining.max(0),
            server_ts: now,
        };
        true
    }

    fn broadcast_state(&self, now: i64) {
        let _ = self.tx.send(WatchServerMessage::State {
            state: self.state.clone(),
            server_now: now,
        });
    }

    fn is_controller(&self, key: Option<&str>) -> bool {
        key.is_some_and(|k| constant_time_eq(k.as_bytes(), self.control_key.as_bytes()))
    }
}

struct Inner {
    rooms: Mutex<HashMap<String, Room>>,
    driver_started: AtomicBool,
}

/// 一起看房间服务。
pub struct WatchService {
    inner: Arc<Inner>,
}

/// 加入房间后拿到的连接信息（WebSocket handler 消费）。
pub struct WatchJoin {
    /// 是否持有控制密钥（遥控端）
    pub controller: bool,
    pub playlist: Arc<Vec<TvItem>>,
    pub state: PlaybackState,
    pub server_now: i64,
    /// 状态广播订阅（必须在读取快照之前订阅，避免漏掉中间的广播）
    pub rx: broadcast::Receiver<WatchServerMessage>,
}

impl Default for WatchService {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchService {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                rooms: Mutex::new(HashMap::new()),
                driver_started: AtomicBool::new(false),
            }),
        }
    }

    /// 启动后台 tick 驱动（首次建房时在 tokio runtime 内调用一次即可；Weak 引用避免泄漏服务）。
    fn ensure_driver(&self) {
        if self.inner.driver_started.load(Ordering::Acquire) {
            return;
        }
        // 没有 tokio runtime（例如同步单测）时不启动后台驱动，测试自己调用 tick() 注入时间；
        // 真实服务里 create 一定在 async handler 中调用。
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        if self.inner.driver_started.swap(true, Ordering::AcqRel) {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        handle.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(WATCH_TICK_MS));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                WatchService { inner }.tick(now_ms());
            }
        });
    }

    /// 清理超过 TTL 的空房间（调用方需持有 rooms 锁）。
    fn sweep_locked(rooms: &mut HashMap<String, Room>) {
        let ttl = Duration::from_secs(WATCH_ROOM_TTL_SECS);
        rooms.retain(|_, r| r.clients > 0 || r.empty_since.is_none_or(|t| t.elapsed() < ttl));
    }

    fn generate_code(rooms: &HashMap<String, Room>) -> String {
        loop {
            let uuid = uuid::Uuid::new_v4();
            let b = uuid.as_bytes();
            let n = ((b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32) % 1_000_000;
            let code = format!("{n:0width$}", width = WATCH_CODE_LEN);
            if !rooms.contains_key(&code) {
                return code;
            }
        }
    }

    /// 创建房间（片单由调用方按 TV source 生成并作为快照固定下来）。
    pub fn create(&self, playlist: Vec<TvItem>) -> Result<WatchCreateResponse, AppError> {
        self.ensure_driver();
        let now = now_ms();
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        Self::sweep_locked(&mut rooms);
        if rooms.len() >= WATCH_MAX_ROOMS {
            return Err(AppError::Unprocessable(
                "放映房间数量已达上限，请稍后再试".to_string(),
            ));
        }
        let code = Self::generate_code(&rooms);
        let control_key = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let playlist = Arc::new(playlist);
        let state = PlaybackState {
            index: 0,
            playing: !playlist.is_empty(),
            position_ms: 0,
            server_ts: now,
        };
        let (tx, _) = broadcast::channel(64);
        let room = Room {
            code: code.clone(),
            control_key: control_key.clone(),
            playlist: Arc::clone(&playlist),
            state: state.clone(),
            tx,
            clients: 0,
            empty_since: Some(Instant::now()),
        };
        rooms.insert(code.clone(), room);
        Ok(WatchCreateResponse {
            code,
            control_key,
            state,
            playlist: (*playlist).clone(),
            server_now: now,
            lan_urls: Vec::new(),
        })
    }

    /// 查询房间公开信息（状态 + 片单，不含控制密钥）。
    pub fn info(&self, code: &str) -> Result<WatchRoomInfo, AppError> {
        let now = now_ms();
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        Self::sweep_locked(&mut rooms);
        let room = rooms.get_mut(code).ok_or(AppError::NotFound)?;
        if room.advance_if_due(now) {
            room.broadcast_state(now);
        }
        Ok(WatchRoomInfo {
            code: room.code.clone(),
            state: room.state.clone(),
            playlist: (*room.playlist).clone(),
            server_now: now,
            connected: room.clients,
        })
    }

    /// 加入房间（WebSocket 升级成功后调用）：返回角色、当前状态快照与广播订阅。
    pub fn join(&self, code: &str, key: Option<&str>, now: i64) -> Result<WatchJoin, AppError> {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let room = rooms.get_mut(code).ok_or(AppError::NotFound)?;
        if room.clients >= WATCH_MAX_CLIENTS_PER_ROOM {
            return Err(AppError::Unprocessable(
                "房间连接数已满，请稍后再试".to_string(),
            ));
        }
        if room.advance_if_due(now) {
            room.broadcast_state(now);
        }
        // 先订阅再读快照：保证订阅后不会漏掉状态广播（重复帧对客户端幂等）
        let rx = room.tx.subscribe();
        let controller = room.is_controller(key);
        let playlist = Arc::clone(&room.playlist);
        let state = room.state.clone();
        room.clients += 1;
        room.empty_since = None;
        Ok(WatchJoin {
            controller,
            playlist,
            state,
            server_now: now,
            rx,
        })
    }

    /// 连接断开：减少在线数；归零后开始计算空房间 TTL。
    pub fn leave(&self, code: &str) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(room) = rooms.get_mut(code) {
            room.clients = room.clients.saturating_sub(1);
            if room.clients == 0 {
                room.empty_since = Some(Instant::now());
            }
        }
    }

    /// 应用一条遥控指令（校验控制密钥）；状态变化时广播给房间内所有连接。
    #[allow(clippy::too_many_arguments)]
    pub fn command(
        &self,
        code: &str,
        key: Option<&str>,
        action: WatchAction,
        index: Option<usize>,
        position_ms: Option<i64>,
        now: i64,
    ) -> Result<(), AppError> {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let room = rooms.get_mut(code).ok_or(AppError::NotFound)?;
        if !room.is_controller(key) {
            return Err(AppError::Forbidden(
                "只有房主或扫码获得遥控权的设备可以控制".to_string(),
            ));
        }
        // 先按当前时刻推进（比如刚好到翻页点了），再应用指令
        room.advance_if_due(now);
        let len = room.playlist.len();
        let cur_pos = room.position_at(now);
        let cur_index = room.state.index;
        let playing = room.state.playing;
        let mut changed = false;
        match action {
            WatchAction::Next => {
                if len > 0 {
                    room.state = PlaybackState {
                        index: (cur_index + 1) % len,
                        playing,
                        position_ms: 0,
                        server_ts: now,
                    };
                    changed = true;
                }
            }
            WatchAction::Prev => {
                if len > 0 {
                    room.state = PlaybackState {
                        index: (cur_index + len - 1) % len,
                        playing,
                        position_ms: 0,
                        server_ts: now,
                    };
                    changed = true;
                }
            }
            WatchAction::Play => {
                room.state = PlaybackState {
                    index: cur_index,
                    playing: true,
                    position_ms: cur_pos,
                    server_ts: now,
                };
                changed = true;
            }
            WatchAction::Pause => {
                room.state = PlaybackState {
                    index: cur_index,
                    playing: false,
                    position_ms: cur_pos,
                    server_ts: now,
                };
                changed = true;
            }
            WatchAction::Seek => {
                if let Some(pos) = position_ms {
                    let clamped = match room
                        .playlist
                        .get(cur_index)
                        .and_then(Room::item_duration_ms)
                    {
                        Some(d) => pos.clamp(0, d.max(0)),
                        None => pos.max(0),
                    };
                    room.state = PlaybackState {
                        index: cur_index,
                        playing,
                        position_ms: clamped,
                        server_ts: now,
                    };
                    changed = true;
                }
            }
            WatchAction::Select => {
                if let Some(i) = index {
                    if i >= len {
                        return Err(AppError::BadRequest(format!(
                            "媒体序号超出范围：{i}（共 {len} 条）"
                        )));
                    }
                    room.state = PlaybackState {
                        index: i,
                        playing,
                        position_ms: 0,
                        server_ts: now,
                    };
                    changed = true;
                }
            }
        }
        if changed {
            room.broadcast_state(now);
        }
        Ok(())
    }

    /// 推进所有播放中的房间：到点的自动翻页并广播；顺便清理过期空房间。
    /// 后台驱动每 `WATCH_TICK_MS` 调用一次；单元测试可直接注入 `now` 验证时间线。
    pub fn tick(&self, now: i64) {
        let mut rooms = self.inner.rooms.lock().unwrap_or_else(|e| e.into_inner());
        for room in rooms.values_mut() {
            if room.advance_if_due(now) {
                room.broadcast_state(now);
            }
        }
        Self::sweep_locked(&mut rooms);
    }

    /// 当前内存中的房间数（测试与诊断用）。
    pub fn room_count(&self) -> usize {
        self.inner
            .rooms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MediaItem;

    fn item(id: i64, kind: &str, duration_ms: Option<i64>) -> TvItem {
        TvItem {
            media: MediaItem {
                id,
                kind: kind.to_string(),
                taken_at: 0,
                duration_ms,
                width: None,
                height: None,
                thumb_url: None,
                file_url: String::new(),
                view_url: String::new(),
                view_state: "ready".to_string(),
            },
            caption: String::new(),
            source: "latest".to_string(),
        }
    }

    fn photos(n: i64) -> Vec<TvItem> {
        (1..=n).map(|id| item(id, "photo", None)).collect()
    }

    #[test]
    fn create_generates_unique_six_digit_codes_and_initial_state() {
        let service = WatchService::new();
        let a = service.create(photos(2)).unwrap();
        let b = service.create(photos(1)).unwrap();
        assert_eq!(a.code.len(), WATCH_CODE_LEN);
        assert!(a.code.chars().all(|c| c.is_ascii_digit()));
        assert_ne!(a.code, b.code);
        assert!(a.control_key.len() >= 32);
        assert_eq!(a.state.index, 0);
        assert!(a.state.playing);
        assert_eq!(a.playlist.len(), 2);
        assert_eq!(service.room_count(), 2);

        // 空片单：不自动播放
        let empty = service.create(Vec::new()).unwrap();
        assert!(!empty.state.playing);
    }

    #[test]
    fn commands_require_control_key() {
        let service = WatchService::new();
        let room = service.create(photos(3)).unwrap();
        let now = room.server_now;
        // 无密钥 / 错误密钥 → Forbidden
        assert!(matches!(
            service.command(&room.code, None, WatchAction::Next, None, None, now),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            service.command(
                &room.code,
                Some("wrong"),
                WatchAction::Next,
                None,
                None,
                now
            ),
            Err(AppError::Forbidden(_))
        ));
        // 正确密钥：next / prev / select
        service
            .command(
                &room.code,
                Some(&room.control_key),
                WatchAction::Next,
                None,
                None,
                now,
            )
            .unwrap();
        assert_eq!(service.info(&room.code).unwrap().state.index, 1);
        service
            .command(
                &room.code,
                Some(&room.control_key),
                WatchAction::Prev,
                None,
                None,
                now,
            )
            .unwrap();
        assert_eq!(service.info(&room.code).unwrap().state.index, 0);
        service
            .command(
                &room.code,
                Some(&room.control_key),
                WatchAction::Select,
                Some(2),
                None,
                now,
            )
            .unwrap();
        assert_eq!(service.info(&room.code).unwrap().state.index, 2);
        // 越界 select → BadRequest
        assert!(matches!(
            service.command(
                &room.code,
                Some(&room.control_key),
                WatchAction::Select,
                Some(9),
                None,
                now
            ),
            Err(AppError::BadRequest(_))
        ));
        // 不存在的房间 → NotFound
        assert!(matches!(
            service.command(
                "000000",
                Some(&room.control_key),
                WatchAction::Next,
                None,
                None,
                now
            ),
            Err(AppError::NotFound)
        ));
    }

    #[test]
    fn pause_freezes_position_and_play_resumes_from_it() {
        let service = WatchService::new();
        let room = service.create(photos(2)).unwrap();
        let t0 = room.server_now;
        let key = Some(room.control_key.as_str());
        // 播放 3 秒后暂停：位置应冻结在约 3000ms
        service
            .command(&room.code, key, WatchAction::Pause, None, None, t0 + 3_000)
            .unwrap();
        let paused = service.info(&room.code).unwrap().state;
        assert!(!paused.playing);
        assert_eq!(paused.position_ms, 3_000);
        // 暂停期间 tick 很久也不会翻页
        service.tick(t0 + 60_000);
        assert_eq!(service.info(&room.code).unwrap().state.index, 0);
        // 恢复播放：从 3000ms 继续（server_ts 重新锚定）
        let t1 = t0 + 61_000;
        service
            .command(&room.code, key, WatchAction::Play, None, None, t1)
            .unwrap();
        let resumed = service.info(&room.code).unwrap().state;
        assert!(resumed.playing);
        assert_eq!(resumed.position_ms, 3_000);
        assert_eq!(resumed.server_ts, t1);
    }

    #[test]
    fn seek_clamps_to_item_duration() {
        let service = WatchService::new();
        let room = service
            .create(vec![item(1, "video", Some(10_000)), item(2, "photo", None)])
            .unwrap();
        let key = Some(room.control_key.as_str());
        let t0 = room.server_now;
        // 先暂停，避免拖到末尾后立刻触发自动翻页
        service
            .command(&room.code, key, WatchAction::Pause, None, None, t0)
            .unwrap();
        service
            .command(&room.code, key, WatchAction::Seek, None, Some(99_999), t0)
            .unwrap();
        let st = service.info(&room.code).unwrap().state;
        assert_eq!(st.index, 0);
        assert_eq!(st.position_ms, 10_000);
        service
            .command(&room.code, key, WatchAction::Seek, None, Some(-500), t0)
            .unwrap();
        assert_eq!(service.info(&room.code).unwrap().state.position_ms, 0);
    }

    #[test]
    fn tick_auto_advances_photos_and_wraps() {
        let service = WatchService::new();
        let room = service.create(photos(2)).unwrap();
        let t0 = room.server_now;
        // 还差 1ms 到 8 秒：不翻页
        service.tick(t0 + WATCH_PHOTO_MS - 1);
        assert_eq!(service.info(&room.code).unwrap().state.index, 0);
        // 到点：翻到第 2 张，位置从 1ms 继续
        service.tick(t0 + WATCH_PHOTO_MS + 1);
        let st = service.info(&room.code).unwrap().state;
        assert_eq!(st.index, 1);
        assert_eq!(st.position_ms, 1);
        assert!(st.playing);
        // 再过两个 8 秒：循环回第 1 张
        let t1 = st.server_ts;
        service.tick(t1 + WATCH_PHOTO_MS + 5);
        assert_eq!(service.info(&room.code).unwrap().state.index, 0);
    }

    #[test]
    fn tick_respects_video_duration_and_ignores_unknown_duration() {
        let service = WatchService::new();
        let room = service
            .create(vec![item(1, "video", Some(5_000)), item(2, "video", None)])
            .unwrap();
        let t0 = room.server_now;
        service.tick(t0 + 4_999);
        assert_eq!(service.info(&room.code).unwrap().state.index, 0);
        service.tick(t0 + 5_001);
        // 切到第二段视频（时长未知）：停在 index 1，不再自动前进
        let st = service.info(&room.code).unwrap().state;
        assert_eq!(st.index, 1);
        service.tick(t0 + 5_000 + 24 * 3600 * 1000);
        assert_eq!(service.info(&room.code).unwrap().state.index, 1);
    }

    #[tokio::test]
    async fn join_leave_tracks_clients_and_validates_key() {
        let service = WatchService::new();
        let room = service.create(photos(1)).unwrap();
        let now = room.server_now;
        let control = service
            .join(&room.code, Some(&room.control_key), now)
            .unwrap();
        assert!(control.controller);
        let follower = service.join(&room.code, None, now).unwrap();
        assert!(!follower.controller);
        let wrong = service.join(&room.code, Some("nope"), now).unwrap();
        assert!(!wrong.controller);
        assert_eq!(service.info(&room.code).unwrap().connected, 3);
        service.leave(&room.code);
        service.leave(&room.code);
        service.leave(&room.code);
        assert_eq!(service.info(&room.code).unwrap().connected, 0);
        assert!(service.join("missing", None, now).is_err());
    }

    #[test]
    fn empty_rooms_expire_after_ttl_but_occupied_rooms_stay() {
        let service = WatchService::new();
        let room = service.create(photos(1)).unwrap();
        // 人为把空房间的 empty_since 拨到 TTL 之前
        {
            let mut rooms = service.inner.rooms.lock().unwrap();
            let r = rooms.get_mut(&room.code).unwrap();
            r.empty_since = Some(Instant::now() - Duration::from_secs(WATCH_ROOM_TTL_SECS + 1));
        }
        service.tick(room.server_now);
        assert_eq!(service.room_count(), 0);
        assert!(service.info(&room.code).is_err());

        // 有人在线时不会被清理
        let occupied = service.create(photos(1)).unwrap();
        let _joined = service
            .join(&occupied.code, None, occupied.server_now)
            .unwrap();
        {
            let mut rooms = service.inner.rooms.lock().unwrap();
            rooms.get_mut(&occupied.code).unwrap().empty_since =
                Some(Instant::now() - Duration::from_secs(WATCH_ROOM_TTL_SECS + 1));
        }
        service.tick(occupied.server_now);
        assert_eq!(service.room_count(), 1);
    }

    #[tokio::test]
    async fn state_changes_are_broadcast_to_subscribers() {
        let service = WatchService::new();
        let room = service.create(photos(2)).unwrap();
        let mut joined = service.join(&room.code, None, room.server_now).unwrap();
        service
            .command(
                &room.code,
                Some(&room.control_key),
                WatchAction::Next,
                None,
                None,
                room.server_now + 10,
            )
            .unwrap();
        let msg = joined.rx.recv().await.unwrap();
        match msg {
            WatchServerMessage::State { state, .. } => assert_eq!(state.index, 1),
            other => panic!("应收到 State 广播，实际是 {other:?}"),
        }
    }
}
