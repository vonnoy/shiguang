# 开发进度与交接（Progress & Handoff）

> **最后更新：2026-12-30**
> 新会话请先读本文件，再按需读 [`docs/ROADMAP.md`](ROADMAP.md) / [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) / [`docs/READING_GUIDE.md`](READING_GUIDE.md) / [`docs/CONFIGURATION.md`](CONFIGURATION.md)。
> 本文件记录：已完成里程碑、分支与 PR 状态、已锁定的决策、**下一步任务的详细执行要点**、验证命令与踩坑。

---

## 1. 一句话现状

- `main` 基线：`21ea53e`（v0.1.0）。
- **M0（工程地基）已完成**，提交在 `feat/m0-foundation`；**M1（一起看多端同步）已完成**，提交在 `feat/m1-watch-together`（堆叠在 M0 上）。两个分支都已 push 到 `origin`。
- **PR 尚未创建/合并**：本机没有 `gh` CLI 也没有 token，需用户在 GitHub 页面点链接创建（见第 2 节）。
- **下一步按约定是 M2「媒体级检索 + 地图」**，然后 M3「成员体系 + 分享链接」，M4 持续优化/重构/crate（见第 5–7 节）。
- 代码在本地全部通过：Rust 219 项测试、前端 79 项测试、E2E 13 条（冒烟 5 + 视觉回归 7 + 一起看 1）。详见第 3、8 节。

---

## 2. 分支、提交与 PR

| 分支 | 基于 | 提交 | 状态 |
| --- | --- | --- | --- |
| `feat/m0-foundation` | `main`（`21ea53e`） | `4783c55` workspace + `sg-singleflight` / `sg-timing`；`ab43b95` ts-rs 类型生成；`2ac5a80` 视觉回归；`42cc6dd` 修复时间轴偶发自动滚动 | 已 push；**PR 待创建** |
| `feat/m1-watch-together` | `feat/m0-foundation` | `089dacd` 一起看多端同步；之后会追加一个进度文档提交 | 已 push；**PR 待创建（堆叠在 M0 上）** |

**PR 创建链接（无 gh CLI，需在浏览器打开）**

1. M0 PR（base `main` ← `feat/m0-foundation`）：
   <https://github.com/vonnoy/shiguang/pull/new/feat/m0-foundation>
   建议标题：`M0: 工程地基（workspace + 内部 crate + ts-rs 类型生成 + 视觉回归）`
2. M1 PR（base `feat/m0-foundation` ← `feat/m1-watch-together`）：
   <https://github.com/vonnoy/shiguang/compare/feat/m0-foundation...feat/m1-watch-together?expand=1>
   建议标题：`M1: 一起看多端同步放映（TV 建房二维码 + 手机遥控/跟看）`

**下一会话开新分支前先确认**：M0 / M1 是否已合并。若已合并，把 `feat/m1-watch-together` rebase 到最新 `main` 并把 PR 改基到 `main`；然后从最新 `main`（或 `feat/m1-watch-together`）切 `feat/m2-search-map`。

**关于 push 的约定**：公开仓库的 push / 建 PR / 打 tag / 发布 Release 一律先得到用户确认（本次两个分支的 push 已获用户同意）。

---

## 3. 已完成里程碑（含验收状态）

### 3.1 M0 工程地基

| 项 | 做了什么 | 关键文件 |
| --- | --- | --- |
| Workspace | 根 `Cargo.toml` 保留 `shiguang` 包 + `[workspace] members = ["crates/*"] resolver = "3"`；两个内部 crate（edition 2024 / MSRV 1.100.1 / MIT / `publish = false`） | `Cargo.toml`、`crates/sg-*/` |
| `sg-singleflight` | `KeyedLock<K>`（per-key 异步互斥，guard drop 自动清理空条目、表过大时清理空闲条目）+ `SingleFlight<K,V,E>`（独立任务执行、结果以 `Arc` 共享）；替换 `thumbnail.rs` 的 `ThumbLockMap` 与 `upload/chunk.rs` 的 `chunk_locks` | `crates/sg-singleflight/src/lib.rs`、`src/service/thumbnail.rs`、`src/service/upload/{mod,chunk}.rs` |
| `sg-timing` | 耗时追踪抽为独立 crate；`src/utils/timing.rs` 只 `pub use sg_timing::*`（保留 379 处调用）；日志 target 全部统一为 **`sg_timing`**（含 `http/router.rs` 请求级日志）；看全链路：`RUST_LOG=sg_timing=debug` | `crates/sg-timing/src/lib.rs`、`src/utils/timing.rs`、`src/http/router.rs` |
| ts-rs 类型生成 | 63+6 个模型/响应类型生成到 `web/src/api/types/generated/`；`web/src/api/types/*.ts` 改为 re-export（仅 `Dimension` / `HideReason` 手写）；字面量联合用 `#[ts(type = "...")]` 保留；`UploadSessionStatus` 强类型化；`Browse` 排除生成目录；CI 与 `tools/check.ps1` 加类型漂移检查；`.gitattributes` 标记 `linguist-generated` | `.cargo/config.toml`、`src/models/*.rs`、`src/api/{feed,media,upload/session,admin/auto_tag}.rs`、`src/service/scanner/mod.rs`、`web/src/api/types/**`、`.github/workflows/ci.yml` |
| 视觉回归 | `web/e2e/visual.spec.ts` 7 张：首页深/浅、媒体详情、TV、上传、后台待整理队列、移动端首页；确定性：`page.clock.setFixedTime`、固定 `Math.random`、mock 一言/DummyJSON/Open-Meteo、手动固定天气 `sunny`（不依赖定位/安全上下文）、夹具 PNG 渐变图 + 内嵌固定 EXIF 拍摄时间 `2099-12-31 12:00:00`（永不进入「那年今日」）、首页新入库横幅来源文案用 mask；**仓库只提交 `-linux` 基线**（`-win32/-darwin` 已 gitignore）；CI 安装 `fonts-noto-cjk` 并保留 diff 产物；`playwright.config.ts` 支持 `E2E_EXTERNAL_SERVER=1` / `E2E_BASE_URL=...` 连接外部已启动服务（生成 Linux 基线用） | `web/e2e/visual.spec.ts`、`web/e2e/visual.spec.ts-snapshots/*-linux.png`、`web/e2e/fixture.mjs`、`web/playwright.config.ts`、`.github/workflows/ci.yml` |
| 修复时间轴自动滚动 | TanStack Virtual 的 `resizeItem` 误把首页行（index 0）高度变化当「整行在视口上方」，`applyScrollAdjustment(+977)` 把 `.timeline__scroll` 滚到底。修复：`virtualizer.shouldAdjustScrollPositionOnItemSizeChange = (item,...) => item.index !== 0 && item.start + item.size <= (instance.scrollOffset ?? 0)`；视觉测试移除临时重置滚动逻辑并新增 `expectTimelineAtTop` 回归断言 | `web/src/pages/Timeline.tsx`、`web/e2e/visual.spec.ts` |
| 其他 | Dockerfile 补 `COPY crates` 与原本遗漏的 `COPY build.rs`；CI / check.ps1 / README 的 cargo 命令改 `--workspace`（非虚拟 workspace 根默认只跑根包） | `Dockerfile`、`tools/check.ps1`、`.github/workflows/ci.yml` |

### 3.2 M1 一起看多端同步

**功能**：TV `/tv` 点「一起看」→ 生成 6 位房间码 + 二维码 + 邀请链接 → 手机扫码（链接 `#k=` 携带 256bit 控制密钥）成为遥控器（上一张/下一张/暂停/播放/选片/视频 ±10 秒）；其它设备打开 `/watch/{code}` 只能跟看；晚加入直接对齐当前条目；服务端时间线驱动：照片 8 秒、视频按 `duration_ms` 自动翻页，三端实时同步。

**后端**
- `src/models/watch.rs`：`PlaybackState { index, playing, position_ms, server_ts }`、`WatchCreateRequest/Response`、`WatchRoomInfo`、`WatchAction`、`WatchClientMessage`（`cmd`/`sync`）、`WatchServerMessage`（`init`/`state`/`error`），全部 ts-rs 导出。
- `src/service/watch.rs`：
  - 内存房间（`HashMap` + `broadcast::Sender`）；6 位数字房间码（UUID 随机）；`control_key` 为两个 UUID simple 拼接（256bit）；`constant_time_eq` 校验。
  - 状态语义：`position_ms` 是 `server_ts`（Unix 毫秒）时刻位置；`playing` 时当前位置 = `position_ms + (now - server_ts)`。
  - 后台驱动：首次 `create` 在 tokio runtime 内懒启动 `ensure_driver`（无 runtime 的同步单测不启动，测试手动 `tick(now)`）；每 250ms `tick` 推进到时的房间并广播。
  - 指令：`next/prev/play/pause/seek/select`；`seek` 夹在 `[0, 当前条目时长]`；`select` 越界 `400`；无/错 key → `403`。
  - 生命周期：空房间保留 `WATCH_ROOM_TTL_SECS = 600`；`WATCH_MAX_ROOMS = 64`（满则 422）；`WATCH_MAX_CLIENTS_PER_ROOM = 12`（满则 422）；`WATCH_PHOTO_MS = 8000`。
  - 单测 9 个：建房/权限/暂停恢复/seek 夹取/照片自动翻页循环/视频时长与未知时长/join-leave 计数/TTL/广播。
- `src/api/watch.rs`：
  - `POST /api/watch/rooms`（`write_routes`：写接口限流 + viewer 门禁）body `{source}`，用 `TvService::playlist` 生成片单快照；响应含 `lan_urls`（`tls::detect_lan_ip` + 配置端口）。
  - `GET /api/watch/rooms/{code}`（公开信息，无 control_key）。
  - `GET /api/watch/rooms/{code}/ws?key=`（viewer 门禁；升级前校验房间存在，避免 101 后立刻断开）：首帧 `init { code, role: "control"|"follow", state, playlist, server_now }`；循环处理 `Text`（解析 `WatchClientMessage`；`cmd` 失败回 `error`；`sync` 回最新 `state`）、`Ping`→`Pong`、广播 `rx.recv()`（`Lagged` 时重发最新状态）、每 20s 服务端 `Ping`；`LeaveGuard` 保证断开时 `leave` 计数归零。
  - 路由：`api/mod.rs` 的 `write_routes` 加 `POST /watch/rooms`，`viewer_routes` 加 `GET /watch/rooms/{code}` 与 `/ws`。
- 集成测试 `tests/api/watch.rs`：创建房间（6 位码、control_key、片单、初始状态、lan_urls）、公开信息不含 control_key、不存在 404、非法 source 400、两个房间码不同。
- 依赖：axum 增加 `ws` 特性（拉入 `tokio-tungstenite 0.29`，已在 `Cargo.lock`）；新增 `futures-util = "0.3"`。

**前端**
- `web/src/hooks/useWatchRoom.ts`：WebSocket 连接/1s→2s→4s→5s 退避重连（3 次失败后提示「可能已结束」但继续重连）；`onmessage` 用 `server_now` 校准 `offsetRef`；`serverNow()`、`actions`（next/prev/play/pause/seek/select/sync）；角色由服务端 `init.role` 决定。
- `web/src/watch.ts` + `watch.test.ts`：`WATCH_PHOTO_MS`、`watchPositionMs`、`watchItemDurationMs`、`pickInviteBase`（origin 是 localhost/127.0.0.1 时优先用 `lan_urls` 里的 http 地址）、`readControlKeyFromHash`、`formatWatchTime`；9 个单测。
- `web/src/pages/WatchPage.tsx`（路由 `/watch/:code`，在 `App.tsx` 顶层 Routes、`ViewerGate` 内，懒加载）：头部房间码/角色徽标/连接状态；舞台照片用 `ViewImage`、视频用 `VideoPlayer`（`syncTimeSec={positionMs/1000}`、`paused={!playing}`、`controls=false`）；底部进度条 + 遥控按钮（仅 `role=control` 可点，跟看端禁用并显示「跟看中 · 由遥控端控制播放」）+ 片单抽屉（`select`）；视频 ±10s 快进快退 + 静音。
- `web/src/pages/TvPage.tsx`：控制栏「一起看」按钮 → `watchApi.create(source)`；邀请面板（二维码用 `qrcode` 的 `toDataURL`、6 位房号、只读邀请链接 `input.watch-invite-url`、复制按钮、继续放映/结束一起看）；房间激活后 `items/currentIndex/pausedNow` 由 `roomWatch` 驱动；本机自动翻页计时器在房间模式下停用；进度条切 `.tv__progress--synced`（`scaleX(外推位置/8000)`）；视频传 `syncTimeSec`；切来源/结束房间清理状态；顶部有「一起看 · 房间 code」徽标可重新打开面板。
- `web/src/pages/tv/TvControls.tsx`：新增 `roomActive`、`roomBusy`、`onToggleRoom` 与按钮；`web/src/pages/tv/useTvInput.ts`：`setPaused(fn)` 改为 `togglePause()` 回调（键盘空格/点击画面）。
- `web/src/components/video/types.ts` + `useVideoPlayer.ts`：新增 `syncTimeSec?: number | null`，与 `currentTime` 偏差 > 1.2 秒才 seek（依赖 `duration` 以便暂停晚加入、元数据加载后补一次对齐）。
- `web/src/api/watch.ts`：`create/info/wsUrl`（`http→ws`，兼容 `VITE_API_BASE`）/`inviteUrl`/`followUrl`；`web/src/api/types/watch.ts` 为生成类型 re-export，`types/index.ts` 导出。
- `web/src/styles/watch.css`：手机端页面 + TV 邀请面板样式（用 `--o-*` 语义变量），随 WatchPage / TvPage 懒加载。
- E2E `web/e2e/watch.spec.ts`（真实后端 + 真实 WebSocket）：确保 ≥2 张媒体（`fixture.mjs` 的 `buildFixturePng(variant)`，variant=1 反转渐变）→ TV 建房 → 校验 6 位码/二维码/邀请链接 → 手机带 `#k` 加入为「遥控器」→ 下一张两端 2/2 → 暂停电视出暂停标识 → 跟看端只带房间码晚加入直接 2/2 且按钮禁用 → 播放后约 8 秒服务端自动翻面三端一致回到 1/2 → 结束房间。
- 视觉基线 `tv-{win32,linux}.png` 因控制栏新增按钮已更新（其余 6 张不变）。

**M1 已知边界**
- 房间与状态仅在内存（重启失效）；无弹幕/聊天/投屏 Cast；`/watch` 手机页暂未加视觉回归基线；视频 `duration_ms` 未知时服务端不自动翻页（需遥控切下一张）；视频同步阈值 1.2s，弱网可能追帧；跟看端复用同一份片单快照（创建房间时固定），期间新入库媒体不会进入房间。

### 3.3 当前验证基线（本地最后一次全部通过）

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --check` | ✅ |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ |
| `cargo test --workspace` | ✅ 219 项：`sg-singleflight` 7 + `sg-timing` 3 + 主库 171（93 原有单测 + 69 条 ts-rs 导出测试（含 watch 类型 6 条）+ 9 个 watch 单测）+ 集成 38（37 + `tests/api/watch.rs` 1） |
| `npm run lint` | ✅ 0 error（108 个原有 warn，a11y/hooks 为主） |
| `npm test` | ✅ 17 文件 79 项（新增 `src/watch.test.ts` 9 项） |
| `npm run build` | ✅ |
| `npm run e2e` | ✅ 13 条：smoke 5 + visual 7 + watch 1（顺序固定：`smoke` → `visual` → `watch`，watch 在 visual 之后上传第 2 张媒体，不影响视觉基线） |
| 类型漂移 | ✅ `cargo test` 后 `web/src/api/types/generated/` 无额外 diff |

**未在本地验证、依赖 PR 后 CI 确认**：`docker build`（Dockerfile 改了 COPY，但未实际构建镜像）、Windows CI job、MSRV `1.100.1`（本机 Rust 1.101.0）。CI 首次运行若视觉回归因字体/Chromium 小版本有细微差异，按第 8 节流程用容器重新生成 `-linux` 基线。

---

## 4. 已锁定的产品 / 技术决策（不要重复询问）

**大目标**：求职作品集打磨 + 真实家庭长期使用 + 学习技术深度（三者同一套产出：代码 + 测试 + 文档 + 可讲的故事）。

**节奏与规范**
- 一个里程碑一个分支 / PR；每个里程碑都包含：代码 + 单测/集成测试 + Vitest（新逻辑）+ E2E（如适用）+ 文档更新（README / ARCHITECTURE / CONFIGURATION / ROADMAP；本文件）。
- 保持 `intranet` 免密体验与旧 `.env` 行为不回退；`migrations/*.sql` 只增不改；浏览查询必须带 `visible_media_condition` 与隐藏过滤。
- 版本号暂保持 `0.1.0`，等 M1 合并后由用户决定是否升 `0.2.0`。
- **crate 策略**：先以 workspace 内部 crate 验证；第一批已抽 `sg-singleflight` / `sg-timing`；第二批候选 `startup-banner`、`resumable-upload` 等。

**M0 相关**
- crate 名 `sg-singleflight`、`sg-timing`；timing 日志 target 改为 `sg_timing`；视觉基线只提交 `-linux`；ts-rs 字面量联合先用 `#[ts(type = "...")]` 注解保留（不把 Rust 字段改成 enum）；Dockerfile 顺手补 `build.rs` 与 `crates`。

**M1 相关**（已实现，见 3.2）
- 大屏/TV 建房，手机扫码当遥控器；仅房主 / 持 `control_key`（扫码获得）可控，其余只读跟看；房间纯内存；WebSocket；6 位数字码 + 二维码；晚加入中途进入；状态 `{index, playing, position_ms, server_ts}` 广播 + `server_now` 时钟校准。

**M2 相关（下一步，已选定的默认方案）**
- **检索**：`/api/media` 增加筛选参数（日期范围、标签、地点、类型、文件名）；现有 ⌘K `SearchOverlay` 合并「媒体」结果组（缩略图网格）；中文短词用 bigram FTS（不引入 jieba 等大词典）；筛选状态进 URL 查询参数（可刷新/可回到过去）；**不做** CLIP 语义搜索（仅记入 ROADMAP）。
- **地图**：前端用 **Leaflet + markercluster**（允许新增 npm 依赖）；瓦片 URL 通过 `SHIGUANG_MAP_TILE_URL` 可配置，**默认不配置时隐藏地图入口**（隐私优先）；CSP `img-src` 按配置放行瓦片域名；地图点聚合 + 点击跳转按地点筛选的时间轴；地图数据以 `media.gps_lat/gps_lon` 为准（无 GPS 的媒体通过地点标签回退可选）。
- 以上是用户已确认方向；具体细节（如 env 变量名、搜索返回条数/分页）可按合理默认实现并在汇报中说明。

**M3 相关（后续，已选定默认方案）**
- 成员登录：**内网免密但可选成员 profile（首次选择，记在本机），public 模式成员可用各自口令或共享口令**；旧 `admin/upload/viewer` 三共享口令保留兼容并存。
- 会话持久化：推荐 SQLite `session` 表（可撤销/审计；实现前如换方案需说明）；审计日志最小版（成员登录、上传/删除/恢复/隐藏、分享链接生成与撤销，保留 90 天可配置）。
- 分享链接：**只读合集/相册分享 + 访客上传（事件相册）都做**；访客上传进后台「待审核」队列，管理员一键入库；token 规格：256-bit 随机、DB 只存 SHA-256、默认 7 天过期、可选访问口令、可撤销、可设最大上传数（不做一次性）；分享页复用现有浏览站样式；`X-Viewer-Id` 保留并绑定到成员 id。

**M4 / 工程默认**
- `/metrics` 优先手写 Prometheus 文本（零新依赖）；全量扫描内存优化做「投影分页」（`list_all_for_scan`），SQLite 读写分离池暂不动；缓存 TTL/LRU 统一 + 孤儿缓存巡检；限流统一（`WriteRateLimiter` 与 `UploadService::check_rate` 重复）；`#[timed]` 过程宏可选；CSS 先补截图回归再加 `@layer` + 按路由拆分；`chrono → time`；清理 Biome a11y warn；自写解析器加 fuzz/property 测试；bench 纳入 CI 阈值；`startup-banner` / `resumable-upload` 之后评估 crate。

---

## 5. 下一步：M2「媒体级检索 + 地图」执行清单

> 开工前先与用户确认 M0/M1 PR 已合并，并从最新分支切 `feat/m2-search-map`。

### 5.1 已核实的现状（省去重新调研）

- `media` 表**已有 GPS**：`gps_lat` / `gps_lon` / `gps_checked`（迁移 `0006_phase6.sql`）；`repository/auto_tag.rs::gps_points()` 已有查询（后台候选地点用）。
- FTS5 目前只覆盖帖子、标签（trigram）、合集简介（迁移 `0010`）；**媒体本身没有全文索引**；中文 2 字词因 `>= 3` 字符门槛回退 `LIKE`（见 `service/search.rs`）。
- `GET /api/media` 目前只有 `cursor/limit/direction`（`src/api/media.rs::ListQuery`，`MediaService::list` → `repository/media/queries.rs::list_stream/list_page`）。排序键 `(taken_at, id)` 双字段游标；列表查询使用 `visible_media_condition` 与 `not_hidden_condition`，并用 `INDEXED BY idx_media_visible_taken`（**注意：加过滤条件后强制索引可能变差，需用 `examples/bench_queries.rs` 验证并调整**）。
- 现有归档计数是预聚合表 + 触发器（迁移 `0014`），不要破坏。
- `web/src/components/SearchOverlay.tsx` 是 ⌘K / `/` 搜索面板；`web/src/pages/Timeline.tsx` 读 `?focus=media:{id}` 与 `?date=YYYY-MM`；`ArchivePanel` 年月跳转。
- `web/src/api/types/` 的媒体/搜索/首页类型均由 ts-rs 生成（`SearchResponse`、`MediaItem`、`ArchiveYear` 等）；改 Rust 结构后要 `cargo test --workspace` 重新生成并提交。
- 路由：新接口加在 `api/mod.rs`：浏览类 GET 放 `viewer_routes`（受访客口令保护）；写接口放 `write_routes`（按 IP 限流）。

### 5.2 后端任务建议

1. **媒体筛选参数（`/api/media`）**
   - `ListQuery` 增加：`from` / `to`（建议 Unix 秒或 `YYYY-MM-DD`，统一文档化）、`tag`（建议 `dimension:value` 或重复参数）、`place`、`kind=photo|video`、`q`（文件名/路径关键字）。保持无参数时行为与现在完全一致。
   - `repository/media/queries.rs`：把筛选条件拼进 `list_stream` / `list_page` 的 WHERE（绑定参数，`AssertSqlSafe` 需在 `api/service/repo` 现有规范内），同时保留 `limit + 1` 游标语义与隐藏/回收站/Live companion 过滤。标签过滤走 `media_tag` join（注意去重 / 与 `visible_media_condition` 组合下的索引与查询计划）。
   - 新增迁移（如 `0016_...sql`）加需要的索引（例如 `media_tag(tag_id, media_id)` 已有？先查清；`media(kind)` 选择度低不建议单列）。用 `cargo run --release --example bench_queries -- 1000000 20` 对比有无过滤条件的耗时与查询计划。
   - 单测/集成测试：组合筛选 + 游标翻页无重复/漏项 + 隐藏设备排除 + 非法参数 400。

2. **媒体级搜索（`/api/search` 扩展）**
   - `SearchService` / `references`：增加 `media` 结果组（建议返回若干 `MediaItem` 卡片，可含总数/分页由你定），并支持复用上述筛选逻辑（至少 `q` 命中标签/地点/文件名）。
   - 中文短词：为标签值 / 地点 / 事件标签建立 **bigram FTS5** 表（触发器维护，或在 `0010` 风格上新增 `tag_bigram_fts` 等），查询时 2 字词走 bigram、≥3 字保留 trigram、失败回退 `LIKE`；写入迁移时对存量数据 `rebuild`。
   - `SearchResponse` 增加字段会改变 ts-rs 生成类型与前端 `SearchOverlay`，同步更新。

3. **地图数据接口**
   - 新增只读接口（放在 `viewer_routes`）：例如 `GET /api/map/points?bbox=...` / `GET /api/map/places`（返回按地点/网格聚合的点、数量、封面缩略图、代表媒体 id、lat/lon），必须带 `visible_media_condition` + 排除 `viewer` 隐藏 + `deleted_at/missing` 过滤；`gps_lat/gps_lon` 非空才显示。
   - 可选：按 `places.json` 地点映射把同地点照片聚合；无 GPS 但有地点标签的媒体是否回退显示——按之前默认「以真实 GPS 点为主，地点标签聚合可选」。
   - 新模型加 `#[derive(TS)] #[ts(export)]`，重新生成前端类型。

### 5.3 前端任务建议

1. **搜索面板**：`SearchOverlay` 增加「媒体」分组（缩略图网格），支持点击跳转 `/media/{id}` 或 `/?focus=media:{id}`；空态/加载/错误沿用现有样式；保留 ⌘K / `/` 与焦点管理。
2. **时间轴筛选**：把 `tag/place/from/to/kind/q` 进 URL 查询参数（可刷新、可分享、浏览器后退恢复）；提供轻量筛选条（清除单个/全部）；确保 `useInfiniteMedia`/virtualizer/`useScrollRestoration` 与 `?focus`/`?date` 不冲突；**新增 UI 后需要更新首页视觉基线**（见第 8 节流程），并补 Vitest（URL 参数纯函数）与 Playwright 用例（筛选后列表变化、刷新保留筛选）。
3. **地图页**：新增路由（建议 `/map` 或 `/places`，懒加载页面 + 独立 CSS `styles/map.css` 随路由懒加载，避免继续膨胀 `orbit.css`）；依赖 `leaflet` + `leaflet.markercluster`（+ `@types/leaflet`，按需）。
   - 瓦片 URL 来自后端配置（需新增环境变量 `SHIGUANG_MAP_TILE_URL`，在 `core/config.rs` 解析并经 e.g. `/api/map/config` 或 `/api/health` 暴露；未配置时前端隐藏地图入口 / 显示未启用提示）；CSP `img-src` 需动态允许瓦片域名（`http/router.rs` 目前是静态 CSP，改成按配置拼装）。
   - 地图点聚合 → 点击聚合点/点 → 跳转 `/?place=...`（或按地点/日期筛选的时间轴）；提供地图加载失败/无 GPS 空态；隐私提示（在线瓦片会暴露浏览区域；默认关闭）。
   - E2E：地图瓦片外部请求在测试中 route mock（或 `SHIGUANG_MAP_TILE_URL` 指向本地空白瓦片）；如加地图页视觉基线需同时更新 `-linux`（Docker 流程见第 8 节）与本地 `-win32`（不提交）。
4. **配置与文档**：更新 `.env.example`、`docs/CONFIGURATION.md`（新 env、新 API、已知限制）、`docs/ARCHITECTURE.md`（检索/地图数据流）、`docs/ROADMAP.md`、本文件；README 功能列表补检索筛选与地图。

### 5.4 M2 验收清单

- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿；`npm run lint` 0 error、`npm test`、`npm run build`、`npm run e2e` 全绿（含新增用例）。
- 无参数 `/api/media` 与 `/api/search` 响应与改动前兼容；100 万条基准不退化（把对比数字写进汇报）。
- 视觉基线如受首页/新页面影响：`-linux` 已用容器更新并验证通过；`-win32` 本地更新但不提交。
- 文档同步更新完毕。

---

## 6. M3「成员体系 + 分享链接」要点（后续）

- **成员**：`member` 表（昵称、头像、角色 admin/member/guest、可选口令 hash）；内网免密模式下首次进入选成员 profile 并记在本机（localStorage / cookie），不强制 PIN；public 模式成员可用各自口令或共享口令（旧 `admin/upload/viewer` 口令保留）。会话持久化到 SQLite `session` 表（可撤销、可看在线设备、重启不掉线）；保留旧 Cookie 行为。审计表 + 后台只读列表（保留 90 天）。
- **分享链接**：`share_link` 表（`token_hash` SHA-256、`scope`、`resource`（合集/帖子/媒体/上传目标）、`expires_at` 默认 7 天、可选 `password`、`max_uploads`、`revoked_at`、`created_by`）；token 256-bit 随机，只在生成时返回明文，DB 只存 hash。路由：`/s/{token}` 只读相册/单媒体/帖子；`/u/{token}` 访客上传到指定合集/日期归属 → 进后台「待审核」队列（新表/状态），管理员审核入库并打 `source=share:<id>`；admin 后台生成/复制/二维码/撤销面板；分享页复用浏览站样式；限流 + 上传类型/大小限制 + 总大小上限；不提供一次性 token。
- 安全：分享 token 访问不绕过 viewer 口令？按“分享链接本身即凭据”放行对应资源，但受 IP 限流；撤销即时生效。
- 测试：Rust 服务/集成测试；前端 Vitest（链接/权限纯逻辑）；E2E（生成分享链接 → 无痕/新上下文打开只读相册；访客上传 → 后台待审核 → 入库）；如后台/页面 UI 变化更新视觉基线（两平台）。
- 迁移与兼容：旧 `.env`、intranet 免密、`X-Viewer-Id` 隐藏记录不能回退；`X-Viewer-Id` 登录成员后隐藏可绑定到成员 id（成员换设备仍生效）。

---

## 7. M4 / 持续优化 backlog（穿插做或 M3 后做）

- 观测：手写 `/metrics`（Prometheus 文本：扫描、代理队列、缓存命中、DB/WAL 大小、房间数等）；后台展示 `integrity_check`。
- 性能：全量扫描 `list_all_for_scan` 改分页/投影；缩略图/代理预热；孤儿缓存（thumbs/proxies/trash）巡检；GET 级短期 SWR；`bench_queries` 纳入 CI 阈值回归；SQLite 读写分离池暂不做。
- 重构：限流器统一（`service/rate_limit.rs` 与 `UploadService::check_rate` 几乎重复）；`Step::new` 379 处手动埋点可考虑内部过程宏 `#[timed]`；`UploadService` 拆分；`ScannerService` 参数结构体；`api/media.rs` 抽文件响应模块；`banner.rs` 拆数据/渲染（为 `startup-banner` crate 做准备）；`orbit.css` 加 `@layer` + 按路由/组件拆（先扩视觉回归）。
- 依赖/安全：`chrono → time`（`cargo audit` 唯一豁免告警）；Biome a11y/hooks 108 个 warn 逐步清零；自写解析器（Range、路径规范化、`.sgbackup` 解包、Live Photo 字节）加 fuzz/proptest。
- 一起看后续：从合集/帖子/搜索结果直接发起房间、Cast/DLNA 投屏、弹幕/聊天、房间持久化（如需要）、`/watch` 手机页视觉基线。
- crate 第二批候选：`startup-banner`、`resumable-upload`（Rust server core + TS npm client）、`trusted-proxy-ip`、`axum-file-range`、`snapshot-archive` 等，按「workspace 内部验证 → 再发布」策略推进。

---

## 8. 环境、验证命令与踩坑

### 8.1 本机环境（Windows 11 + Git Bash）

- Rust 1.101.0（MSRV 1.100.1）、Node 24.19、npm 11.7、Playwright 1.66.1（chromium 浏览器已装）、Docker Desktop 已安装（**需手动启动**，用完 `docker desktop stop`）。
- `ffmpeg` / `ffprobe` 放在 `tools/ffmpeg/`（已 gitignore）；没有时转码类 Rust 测试自动跳过。
- 无 `gh` CLI / token；git remote 为 SSH `git@github.com:vonnoy/shiguang.git`（push 已可用）。
- 网络：Docker Hub / `mcr.microsoft.com` 直接拉取慢或超时；可用镜像源 `docker.1panel.live/library/...`（拉 `node:24-bookworm-slim` 很快）；npm / Playwright 浏览器用 `https://npmmirror.com/mirrors/playwright`；Debian apt 用 USTC 镜像；cargo 配置了 USTC 源（`cargo search` 需 `--registry crates-io`）。
- 不要动真实 `data/` 与 `uploads/`；E2E 在 `web/e2e/.tmp/`。

### 8.2 每次提交前的验证矩阵

```bash
# 仓库根
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # 注意：必须 --workspace，否则只跑根包
cargo test --workspace && git status --porcelain -- web/src/api/types/generated   # 类型漂移检查（应为空）

# web/
npm run lint                      # Biome（生成目录已排除）
npm test                          # Vitest
npm run build                     # tsc --noEmit + vite build
# E2E 前需要：根目录 cargo build（debug 二进制）+ web npm run build
npm run e2e                       # Playwright：smoke 5 + visual 7 + watch 1（单 worker，按文件名顺序）
```

Windows 一键脚本：`powershell -File tools/check.ps1`（含 fmt/clippy/test --workspace、类型漂移检查、npm test、build）。

### 8.3 视觉回归基线维护

- 仓库只提交 `web/e2e/visual.spec.ts-snapshots/*-linux.png`；`*-win32.png` / `*-darwin.png` 在 `.gitignore`，本地生成不提交。
- 修改了影响现有页面的 UI（如 TV 控制栏按钮、首页顶部、后台）后：
  1. Windows 本地更新并验证：`cd web && npx playwright test visual.spec.ts --update-snapshots=all`（**注意必须 `=all`**：不带 `=all` 时本次版本只会写缺失快照，不会重写已变化的）→ 再跑 `npx playwright test visual.spec.ts` 确认稳定。
  2. 更新 Linux 基线（与 CI ubuntu 一致）：
     - 启动 Docker Desktop；创建容器（镜像本地已有 `docker.1panel.live/library/node:24-bookworm-slim`）：
       ```bash
       MSYS_NO_PATHCONV=1 docker run -d --name sg-pw --add-host=host.docker.internal:host-gateway \
         -v 'C:\Users\fengs\Desktop\FengsProjects\shiguang\web:/work' -w /work \
         docker.1panel.live/library/node:24-bookworm-slim sleep infinity
       docker exec sg-pw bash -lc "sed -i 's|http://deb.debian.org|http://mirrors.ustc.edu.cn|g; s|http://security.debian.org|http://mirrors.ustc.edu.cn|g' /etc/apt/sources.list.d/debian.sources 2>/dev/null; apt-get update -qq && apt-get install -y --no-install-recommends fonts-noto-cjk >/dev/null 2>&1 && PLAYWRIGHT_DOWNLOAD_HOST=https://npmmirror.com/mirrors/playwright node node_modules/@playwright/test/cli.js install --with-deps chromium 2>&1 | tail -2"
       ```
     - 宿主机准备夹具并启动服务（0.0.0.0:18787，`web/dist` 为最新构建）：
       ```bash
       node -e "import('./web/e2e/fixture.mjs').then(m=>m.prepare())"
       nohup env SHIGUANG_DEPLOY_MODE=public SHIGUANG_ADMIN_PASSWORD=test-password-123 SHIGUANG_UPLOAD_PASSWORD=test-password-123 \
         SHIGUANG_MEDIA_DIR="<repo>/web/e2e/.tmp/media" SHIGUANG_DATA_DIR="<repo>/web/e2e/.tmp/data" \
         SHIGUANG_WEB_MODE=static SHIGUANG_WEB_DIR="<repo>/web/dist" SHIGUANG_BIND=0.0.0.0 SHIGUANG_PORT=18787 \
         SHIGUANG_HTTPS_PORT=0 SHIGUANG_HTTP3=off SHIGUANG_BACKUP_HOURS=0 SHIGUANG_SLOW_STEP_MS=0 SHIGUANG_SLOW_REQUEST_MS=0 RUST_LOG=warn \
         ./target/debug/shiguang.exe > web/e2e/.tmp/server.out 2>&1 &
       ```
     - 容器内执行更新 + 验证：
       ```bash
       docker exec -e E2E_EXTERNAL_SERVER=1 -e E2E_BASE_URL=http://host.docker.internal:18787 sg-pw \
         node node_modules/@playwright/test/cli.js test visual.spec.ts --update-snapshots=all
       docker exec -e E2E_EXTERNAL_SERVER=1 -e E2E_BASE_URL=http://host.docker.internal:18787 sg-pw \
         node node_modules/@playwright/test/cli.js test visual.spec.ts
       ```
     - 收尾：kill 监听 18787 的 PID（`netstat -ano | grep "0.0.0.0:18787"` + `taskkill //PID <pid> //F`）、`docker rm -f sg-pw`、`docker desktop stop`。
- 视觉测试的确定性约定：浏览器 locale `zh-CN`、timezone `UTC`、colorScheme `light`；`page.clock.setFixedTime(2026-06-15T20:30:00Z)`；`Math.random=()=>0.42`；mock 一言/DummyJSON/Open-Meteo；手动固定天气 `sunny`；首页横幅来源文字用 `mask`；`verify` 中 `expectTimelineAtTop` 断言首页虚拟列表滚动在顶部。

### 8.4 ts-rs 类型生成流程

- 给前端用的 `models/` / API 响应结构体加 `#[derive(TS)] #[ts(export)]`（字段字面量联合用 `#[ts(type = "\"...\" | \"...\"")]`；可选字段 `#[ts(optional)]`；`Option` 字段映射到 `| null`）。
- `.cargo/config.toml` 已配置 `TS_RS_EXPORT_DIR = web/src/api/types/generated`（relative）与 `TS_RS_LARGE_INT=number`。
- 修改后运行 `cargo test --workspace`（会跑 `export_bindings_*` 测试重写 `generated/`），提交生成的 TS；CI 在 `cargo test` 后检查 `git status --porcelain -- web/src/api/types/generated`，有变化即失败。
- 业务域类型文件 `web/src/api/types/*.ts` 只做 re-export；新增域时加 wrapper 并在 `types/index.ts` 导出。
- 生成目录已从 Biome 排除；不要手改 `generated/`。

### 8.5 其他踩坑

- **`cargo test` / `cargo clippy` 必须带 `--workspace`**，否则只覆盖根包（已改 CI 与脚本）。
- 视觉比较有默认阈值（per-pixel 0.2）；验证「视觉回归能抓 CSS 改动」时用明显变化（如 `html { filter: invert(0.9) }`，曾用 `invert(0.2)` 因阈值未失败）。
- 测试中 `WatchService` 的 `tokio::spawn` 驱动在没有 runtime 的同步单测里会 panic——已改为 `ensure_driver` 用 `Handle::try_current()` 判定，无 runtime 时不启动，测试手动 `tick(now)`。
- `TvItem` 在 Rust 里 `#[serde(flatten)] media: MediaItem`，生成的 TS 是**扁平交叉类型**（没有 `.media` 字段，直接 `item.kind/thumb_url/...`）。
- 一起看 TV 在 `localhost` 打开时会用 `lan_urls` 生成二维码；E2E（server 绑定 127.0.0.1）中只能取邀请链接的 `pathname + hash` 再相对打开，不能直接访问 LAN IP。
- E2E 文件顺序按字母：`smoke.spec.ts` → `visual.spec.ts` → `watch.spec.ts`；`watch.spec.ts` 会补第 2 张媒体（variant=1），在 visual 之后不影响视觉基线。
- 海报/背景图、字体加载、动画落定：视觉测试里 `settle()` 等 networkidle + document.fonts + 图片 complete + 额外延时（TV 2.2s 等背景/缩放动画）。
- `docker desktop stop` 之后 Docker engine 需要重启 Docker Desktop 才能用；1ms 镜像源（`docker.1ms.run`）拉大镜像非常慢，优先用 `docker.1panel.live`。
- 编辑 `Cargo.toml` 后注意 `Cargo.lock` 同步提交；`axum` 的 `ws` 特性引入 `tokio-tungstenite 0.29`，已入锁。

---

## 9. M0 + M1 关键文件索引

**新增（后端）**：`crates/sg-singleflight/{Cargo.toml,src/lib.rs}`、`crates/sg-timing/{Cargo.toml,src/lib.rs}`、`.cargo/config.toml`、`src/models/watch.rs`、`src/service/watch.rs`、`src/api/watch.rs`、`tests/api/watch.rs`
**新增（前端）**：`web/src/api/watch.ts`、`web/src/api/types/watch.ts`、`web/src/api/types/generated/*`（69 个，含 6 个 watch 类型）、`web/src/watch.ts`、`web/src/watch.test.ts`、`web/src/hooks/useWatchRoom.ts`、`web/src/pages/WatchPage.tsx`、`web/src/styles/watch.css`、`web/e2e/visual.spec.ts`、`web/e2e/visual.spec.ts-snapshots/*-linux.png`（7）、`web/e2e/watch.spec.ts`
**修改（后端/工程）**：`Cargo.toml`、`Cargo.lock`、`Dockerfile`、`src/api/mod.rs`、`src/core/state.rs`、`src/service/mod.rs`、`src/models/mod.rs`、`src/utils/timing.rs`、`src/http/router.rs`、`src/service/thumbnail.rs`、`src/service/upload/{mod,chunk}.rs`、`src/api/upload/session.rs`、`src/api/{feed,media,admin/auto_tag}.rs`、`src/service/scanner/mod.rs`、`src/models/*.rs`（TS 派生）、`tests/api/main.rs`、`.github/workflows/ci.yml`、`tools/check.ps1`、`.gitignore`、`.gitattributes`
**修改（前端）**：`web/src/api/types/*.ts`（re-export）、`web/src/App.tsx`、`web/src/pages/Timeline.tsx`（滚动修复）、`web/src/pages/TvPage.tsx`、`web/src/pages/tv/{TvControls.tsx,useTvInput.ts}`、`web/src/components/video/{types.ts,useVideoPlayer.ts}`、`web/src/styles/orbit.css`（未改，仅临时验证后还原）、`web/e2e/fixture.mjs`、`web/playwright.config.ts`、`web/biome.json`、`web/src/api/types/index.ts`
**文档**：`README.md`、`docs/ARCHITECTURE.md`、`docs/CONFIGURATION.md`、`docs/ROADMAP.md`、`docs/PROGRESS.md`（本文件）
