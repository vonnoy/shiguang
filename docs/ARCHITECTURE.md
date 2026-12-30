# 架构与源码导读

> 面向想读懂、改得动这个项目的开发者。按「全景 → 启动 → 分层 → 请求 → 数据流 → 前端 → 安全 → 数据 → 文件地图」的顺序阅读即可。
>
> 配套文档：[`README.md`](../README.md)（项目概览与快速开始）、[`docs/CONFIGURATION.md`](CONFIGURATION.md)（环境变量 / API 摘要 / 已知限制）、[`DEPLOYMENT.md`](../DEPLOYMENT.md)（部署运维）、[`docs/ROADMAP.md`](ROADMAP.md)（后续计划与技术债）。

---

## 1. 项目全景

**一句话**：一个单二进制的本地 / 家庭回忆流服务——Rust 后端（axum + SQLite + ffmpeg CLI）托管编译进 exe 的 React 前端，负责扫描照片视频、生成缩略图 / 代理、时间轴浏览、相册整理、家庭互动、上传与 TV 播放。

```
浏览器 / 手机 PWA / TV
        │  HTTP 8787 (明文)   HTTPS 8443 (HTTP/1.1 + HTTP/2)   UDP 8443 (HTTP/3/QUIC)
        ▼
┌────────────────────────── shiguang（Rust 单二进制）──────────────────────────┐
│ bootstrap/    启动：日志/配置 → 实例锁 → SQLite 检查/迁移 → 后台任务 → 监听   │
│ http/router    /api → api::router；其余 → 内嵌前端(web/dist) + SPA fallback    │
│ api/          handler：解析参数 → 调 service → 统一信封 {code,message,data}    │
│ service/      业务：认证 / 上传 / 扫描 / 代理 / 活图 / 备份 / 互动 / 打标…     │
│ repository/   SQL：只在这里写 SQL，所有浏览查询带 visible_media_condition      │
│ client/       ffmpeg / ffprobe 子进程封装（全局并发预算）                      │
│ core/ · http/ · utils/  配置·状态·错误 / 路由·HTTPS·代理 IP / Range·耗时追踪   │
│ models/       serde 数据结构（API 入参/出参、领域对象）                        │
└──────────────────────────────────────────────────────────────────────────────┘
        │                                   │
        ▼                                   ▼
  data/shiguang.db (SQLite WAL)      媒体目录（原始照片/视频，只读不改）
  data/thumbs/ proxies/ live/ trash/ backups/ tls/ upload-sessions/
```

**前端**（`web/`）：React 19 + TypeScript + Vite 8 + react-router 7 + motion + lucide-react，无 UI 组件库，全部自研样式（`web/src/styles/` + 根目录 `styles-*.css`），PWA 用自写 Service Worker。

**分层约定**：

- `api`（不写 SQL）→ `service`（业务）→ `repository`（只写 SQL）；
- 浏览者端不出现「标签 / 整理」概念；
- 原文件不可改：上传原字节落盘，派生文件只写 `data/` 下的 `thumbs / proxies / live / trash`；
- 已发布的 `migrations/*.sql` 不可修改，只能新增；
- 所有浏览查询必须带 `visible_media_condition`（`deleted_at IS NULL AND live_companion_of IS NULL`）。

---

## 2. 启动链路

`src/main.rs` 只有入口，`src/bootstrap/mod.rs::run()` 按步骤编排（实现按阶段拆在同目录子模块：`logging` 日志、`banner` 启动横幅、`lifecycle` 初始化步骤、`servers` HTTPS/HTTP3 与后台服务、`shutdown` 优雅退出）：

`init_tracing → init_crypto → load_config → prepare_data_dir → apply_pending_backup → open_database → build_state → build_app → bind_http → start_extra_servers → print_startup_banner → serve → shutdown_gracefully`

- **启动横幅**（`src/bootstrap/banner.rs`）：全部服务就绪后打印 ASCII 标题 + 四组参数表（运行环境 / 网络与协议 / 存储与外部工具 / 后台任务与功能）；交互式终端带 ANSI 颜色（Windows 自动开启 VT 处理，`NO_COLOR` / `TERM=dumb` / 非 TTY 退化为同布局纯文本）；`SHIGUANG_LOG_FORMAT=json` 时改为输出一条结构化「拾光已就绪」事件；开启文件日志时额外写一条简短的就绪记录。启动步骤的逐条 `info` 日志已降为 `debug`，告警 / 错误仍正常输出。

- **配置**（`src/core/config.rs`）：所有环境变量集中定义。`SHIGUANG_DEPLOY_MODE`（`intranet` / `public`）决定口令校验与限流策略；`find_tool` 自动查找 ffmpeg / ffprobe；`SHIGUANG_SLOW_STEP_MS` / `SHIGUANG_SLOW_REQUEST_MS` 控制慢步骤 / 慢请求告警阈值。
- **服务装配**（`src/core/state.rs`）：Composition Root。`Services::new` 按依赖顺序手动构造 repo → 工具 → service，是理解整张依赖图最快的地方。
- **路由与中间件**（`src/http/router.rs`）：`build_router` 挂 `api::router`、SPA fallback、`TraceLayer`、`CompressionLayer`（br/gzip）、`request_context`（`X-Request-Id` + 耗时追踪 + 慢请求日志）、`security_headers`（CSP 等）、可选 CORS（带凭据）。`WebAssets` 用 `rust-embed` 在 release 内嵌 `web/dist`，嵌入资源零拷贝 + 内容 ETag/304（static 模式按 mtime+size）。
- **统一响应 / 错误**（`src/core/error.rs`、`src/api/response.rs`）：错误 `AppError` → HTTP 状态 + 5 位业务码 + `{code,message,data:null}`；成功 `{code:0,message:"ok",data}`。
- **耗时追踪**（crates/sg-timing，`src/utils/timing.rs` 只做 re-export）：`scope_request` 用 `tokio::task_local!` 把 `request_id` 与阈值带进后续 async 调用；`Step` 在 Drop 时输出结构化日志 `event = step.completed / step.slow`（target `sg_timing`，默认 debug，超阈值 warn）。新增 `pub async fn` 入口包一个 `Step` 即可自动埋点。
- **退出**：等待后台任务收尾 → `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`；Windows 控制台关闭 / 注销 / 关机事件也会触发，缩短后台等待窗口。

---

## 3. 一次请求的完整路径

以 `GET /api/media/{id}` 为例：

```
浏览器 apiGet('/api/media/42')
  → 自动带 X-Viewer-Id（localStorage 随机 id，web/src/viewer.ts）
  → router: TraceLayer → CompressionLayer → request_context(X-Request-Id + timing::scope_request)
            → security_headers → api::router
  → api/media.rs::detail（Path / State / HeaderMap）
      viewer = viewer_from_headers
      admin  = is_admin_request（只认显式管理员凭据）
      MediaService::get_for_viewer(42, viewer, admin)
        → MediaRepository::get(42)（SQLite）
        → 若 !admin 且 hidden_repo.is_hidden(viewer, 42) → 404
      posts = PostService::refs_for_media(42)
      live  = MediaService::live_companion(row)
  → ApiResponse::ok(MediaDetail) → JSON {code:0,message:"ok",data:{...}}
```

几个关键设计：

- **游标分页**：列表排序键统一 `(taken_at, id)` 双字段，`limit + 1` 判断是否还有下一页，`next_cursor` 由前端原样带回，避免 offset 分页在新增 / 隐藏时漏项或重复。
- **隐藏过滤写进 SQL**：`NOT IN (SELECT media_id FROM hidden_media WHERE viewer_id = ?)`，取回后再过滤会让 `limit+1` 失真。
- **路由表**（`src/api/mod.rs`）：浏览者只读、写路由统一挂 `write_rate_limit`，`/admin` 与 `/upload` 各自 nest；`/api` 有独立的 JSON 404 fallback。
- **限流**（`src/service/rate_limit.rs`）：固定窗口计数 + 内存 HashMap，条目过多时清理过期键。

---

## 4. 核心数据流

### 4.1 目录扫描

支持**全量**与**增量**两种扫描（同一时间只跑一个；扫描期间到来的请求会攒到结束后补跑）：

```
全量：bootstrap scanner.try_start() / 上传完成 ensure_scan_soon / POST /api/scan / watcher 队列溢出（need_rescan）
  → ScannerService::try_start 加锁置 running=true → tokio::spawn(run_scan)（内层再 spawn 隔离 panic）
  → collect_media_files 遍历 media_dir（walkdir + 跳过规则）
  → list_all_for_scan 一次载入 path → MediaRow 索引（逐文件不再查库）
  → 逐文件：路径规范 → 对比 mtime/size → 新文件取上传共享哈希（KnownHashes）或计算 SHA-256 / dHash、
    EXIF / ffprobe 元数据（FfmpegClient 全局并发预算）、缩略图（视频优先第 1 秒）、Live Photo 配对、入库
  → 结束后 pair_live_photos + mark_missing_files 全量巡检；标脏自动合集、pending 则补扫

增量（文件监听）：watcher 防抖 600ms 收集相关路径 → ensure_scan_soon_paths(paths)
  → try_start_incremental → run_scan_incremental(paths)：只处理这些路径（find_by_path 单点查询 + process_file）
  → 文件存在：新增 / 修改（未变化自动跳过；之前缺失的文件恢复则清掉 missing 标记）
  → 文件不存在：标记缺失（missing_at）；若是 Live 伴生视频则解除配对
  → 结束同样 pair_live_photos；全量请求优先于增量补跑
```

扫描是幂等的：同一文件靠「路径 + mtime + size + 内容哈希」判定不重复入库；中途失败可按已入库进度断点续跑。`scanner/paths.rs` 统一维护跳过规则（data / target / web / node_modules / 隐藏目录 / 前端项目目录），监听与增量扫描共用同一套口径。

### 4.2 上传（小文件直传 / 大文件分片）

```
小文件：UploadPage → useUploadQueue（并发 2 个 worker；安全上下文且 ≤24MB 才用 WebCrypto 预哈希）
  → POST /api/upload（multipart；XHR 30s 无进度停滞看门狗，自动重试最多 3 次）
  → require_upload（限流 + 口令 / 内网免密）
  → 逐字段 field.chunk() 流式写 .part + 累计 SHA-256 + 前 64 字节魔数校验（不整块读入内存）
  → 大小 / 哈希 / 魔数 / 配置检查 → 重复内容复用 → QuotaReservation → 原子 rename 到 media_dir
  → 触发扫描（入库直接复用上传时算好的 SHA-256 / KnownHashes）

大文件（>4MB 走分片，web/src/pages/upload/transfer.ts）：
  chunk/init（指纹 + 大小 + 哈希）→ 命中旧会话返回 offset 断点续传
  → 分片 4MB 先 arrayBuffer() 读入内存包成 Blob 再 XHR append（120s 无进度看门狗）
  → 偏移必须连续：支持幂等重传，偏移冲突返回 409；超时 / 网络错误重新 init 对齐偏移续传（最多 4 次）
  → chunk/{id}/complete（前端 5 分钟超时）：校验大小 / 魔数 / SHA-256 / 重复 / 配额 → finalize → 删会话
  → 失败项标红并继续其余文件；完成页可「重试失败项」，从服务端偏移续传
```

工程要点：

- **队列挂在路由之上**（`UploadQueueProvider` 包在 `ViewerGate` 外层），切页不会卸载队列 / 中断上传，上传期间申请 Screen Wake Lock。
- **超时与看门狗是必需的**：没有超时的 XHR / fetch 一旦静默停滞会永久挂起整个 worker。
- **iPhone / iOS Safari 细节**：相册多选视频时系统先导出 / 转码 / 下载 iCloud 原片，`input.files` 延迟到达（前端轮询 + 180s 兜底与等待提示）；服务器端分片在 Safari 上曾出现 `File.slice()` 请求体响应不触发 `onload`，前端改为 `arrayBuffer()` 后发送内存 Blob；`continue adding` 等场景在打开选择器前清空 `input.value`，避免 File 引用失效。
- **服务端**（`src/service/upload/`）：`chunk.rs` 会话持久化到 `data/upload-sessions/`，per-session 锁、偏移校验、幂等重传、409 冲突；`paths.rs` 防路径穿越；`pending.rs` 秒传哈希。

### 4.3 缩略图与显示代理

```
GET /api/media/42/view
  → 不需要代理（≤3840 浏览器兼容照片 / 可直接播放视频）→ 原文件流
  → 需要代理：HEIC/HEIF、最长边 >3840 的照片（GIF 除外）、超过 3840×2160 或非兼容视频
  → 未就绪返回 202 + view_state；POST /api/media/42/prepare（幂等、失败冷却）
      ProxyService：信号量限并发 → data/proxies/{id%256}/{id}.v4.jpg 或 {id}.v4.mp4
      照片：HEIC 走 ffmpeg；普通大图走 image crate（EXIF 方向转正 + 缩到 3840），不依赖 ffmpeg
      视频：ffmpeg v4 规格（H.264 High / level 自适应 / 30fps / ≤3840×2160 / AAC / faststart）
  → 前端 useViewUrl 轮询直到 ready → 播放器请求 /view（Range / If-Range）
  → 206 + Content-Range + ReaderStream 流式返回；原文件始终可从 /api/media/{id}/file 下载
```

- **缩略图**（`src/service/thumbnail.rs`）：`make_display_jpeg` 统一解码 → EXIF 转正 → 缩放 → JPEG；常见格式走 image crate，HEIC / 视频回退 ffmpeg；按需生成 + singleflight；解码宽高 / 内存上限 + 并发信号量。默认档 480px（扫描时生成）；响应式档位 `GET /api/media/{id}/thumb?w=320|640|1280` 懒生成到 `thumbs/{id%256}/{id}@{w}.jpg`（各自独立 ETag / 缓存，前端 `srcSet` 与 TV poster/backdrop 使用 1280 档）。
- **代理缓存**（`src/service/proxy/cache.rs`）：按 `SHIGUANG_PROXY_MAX_GB` 上限 LRU 清理；`PROXY_SCHEME_VERSION` 变化使旧缓存自动失效。
- **文件服务**（`src/api/media.rs` + `src/utils/stream.rs`）：RFC 9110 单段 Range 解析、`tokio_util::ReaderStream` 流式发送、ETag / 304、`If-Range`（版本不一致退回 200）、206 / 416。
- **自动整理**（`src/service/auto_tag/`、`auto_collection.rs`、`similar.rs`、`search.rs`）：EXIF GPS 地点（`data/places.json` 映射表）+ 同天事件聚类；dHash 汉明距离找相似照片；FTS5 trigram 全文搜索（<3 字符回退 LIKE）。

### 4.4 隐藏、备份、登录

```
隐藏：浏览者长按 / 右键 → POST /api/hide {media_id, reason} + X-Viewer-Id
  → hidden_media 表 → 该设备后续列表 / 详情 / 缩略图 / 原文件在 SQL / service 层被过滤（404）
  → 后台按原因分组 → 恢复（删记录）或移入回收站（全设备不可见）

备份：POST /api/admin/backups → VACUUM INTO 得到一致 DB 快照 → 收集 DB / data 根文件 / tls / trash
  → spawn_blocking 写 .sgbackup：MAGIC + 清单（路径 / 大小 / SHA-256 / schema_version）+ 文件字节，写时二次校验，原子 rename
恢复：POST /api/admin/backups/{name}/restore → 解包校验路径安全 / 总大小上限 / schema_version 不高于当前程序
  → 暂存 data/restore-pending/ → 下次启动 apply_pending_restore（quick_check → 备份当前 DB → 替换）→ 清理

登录：POST /api/admin/login {password} → 按 (角色, IP) 检查锁定 → constant_time_eq 比较
  → 成功签发随机 token（内存 HashMap，12h）→ Set-Cookie HttpOnly; SameSite=Lax; [Secure]
```

### 4.5 一起看（同步放映）

```
TV /tv 点「一起看」
  → POST /api/watch/rooms {source} → TvService 生成片单快照 → WatchService 建内存房间
    （6 位数字房间码 + 256bit 控制密钥；初始状态 index=0, playing=true, position_ms=0）
  → TV 打开邀请面板：二维码 / 邀请链接 http://<lan-ip>:<port>/watch/{code}#k={control_key}
手机扫码 /watch/{code}#k=...（遥控器）或直接 /watch/{code}（跟看）
  → WebSocket /api/watch/rooms/{code}/ws?key=...
      首帧 Init { code, role, state, playlist, server_now } → 中途加入直接对齐当前条目
      之后服务端状态变化广播 State { state, server_now }（晚到 / 积压可用 {type:"sync"} 重新对齐）
     遥控端发 { type:"cmd", action: next|prev|play|pause|seek|select, index?, position_ms? }
  → WatchService::command 校验 control_key（constant_time_eq）→ 更新权威状态 → 广播
  → 后台驱动每 250ms tick：照片 8 秒 / 视频 duration_ms 到点自动切下一张并广播
```

- **状态语义**：`position_ms` 是 `server_ts`（服务器 Unix 毫秒）时刻的播放位置；`playing=true` 时当前位置 = `position_ms + (now - server_ts)`。客户端每次收到广播用 `server_now` 校准钟差后外推进度（`web/src/watch.ts::watchPositionMs`），视频通过播放器的 `syncTimeSec` 在偏差 > 1.2 秒时校正 `currentTime`，照片进度条直接用外推位置渲染，暂停 / 恢复 / 晚加入都对齐。
- **权限**：创建响应的 `control_key` 只给 TV 与扫码链接；WS 查询参数 `key` 匹配才是 `role=control`，其余连接 `role=follow`（发指令收到 `error` 帧）。邀请链接把密钥放在 `#` 片段，不随请求进入日志。
- **生命周期**：房间在 `WatchService` 内存中（单实例架构）；空房间保留 10 分钟供重连，过期在 tick / 下次创建时清理；房间数上限 64、单房间连接上限 12；WS 每 20 秒发 Ping 保活，连接循环用 `futures_util::StreamExt::split` 拆分读写，断开时 `LeaveGuard` 保证在线计数归零。
- **文件**：`src/models/watch.rs`（状态 / 消息 / API 结构，ts-rs 导出到前端）、`src/service/watch.rs`（房间与时间线 + 单测）、`src/api/watch.rs`（REST + WebSocket handler）、`web/src/hooks/useWatchRoom.ts`（WS 重连与钟差校准）、`web/src/pages/WatchPage.tsx`（手机端遥控 / 跟看）、`web/src/pages/TvPage.tsx`（创建房间 + 二维码面板 + 同步播放）、`web/src/styles/watch.css`。

---

## 5. 前端架构

**入口与分层**（阅读顺序）：

1. `web/src/main.tsx`：Provider 嵌套（ThemeProvider → ToastProvider → MotionConfig → ErrorBoundary → App）+ 全局 CSS 引入顺序（到 `orbit.css` 为止；`admin.css` / `upload-orbit.css` 随路由懒加载）+ Service Worker 注册。
2. `web/src/App.tsx`：路由表（`/tv` 独立；其余在 `MainShell` 的 HideProvider 内，由按 `location.pathname` 重置的 `RouteBoundary` 包住 Suspense + Routes；页面 `lazy` 按需加载）。
3. `web/src/api/client.ts`：`apiRequest` 统一 fetch（`cache: 'no-store'`、超时 AbortController、拆信封、抛 `ApiError`；`VITE_API_BASE` 跨域部署时 `credentials: 'include'`）；`apiGet` 并发去重（inflight map）。上传请求不走这里：`api/upload.ts` 全部走 XHR。
4. `web/src/api/types/`：与后端 `models/` 对应的 TS 类型；`api/*.ts` 按业务域封装。类型本体由 ts-rs 从 Rust 模型生成到 `types/generated/`（`cargo test` 重新生成，CI 校验漂移；`.cargo/config.toml` 设 `TS_RS_EXPORT_DIR` 与 `TS_RS_LARGE_INT=number`），各业务域文件只做 re-export 并保留少量纯前端字面量联合（`Dimension` / `HideReason`）。
5. `web/src/hooks/`：`useInfiniteMedia` / `useInfiniteFeed`（游标分页、取消、去重）、`useViewUrl`（轮询 `/view` 准备状态）、`useCurrentWeather`、`useScrollRestoration`、`useMediaQuery`。
6. 页面与组件：`pages/Timeline.tsx`（编排：`@tanstack/react-virtual` 虚拟滚动、Hero、内容架）+ `pages/timeline/`（`layout.ts` 纯函数布局（有单测）、`preferences.ts` 本地视图偏好、`DensityPopover.tsx` / `MobileToolsSheet.tsx` 受控弹层、`useMediaSelection.ts` 多选批量操作、`usePullToRefresh.ts` 下拉刷新、`ArchivePanel.tsx` 年月跳转）；`pages/MediaDetail.tsx` + `mediaDetail/usePhotoGestures.ts`（手势状态机）；`components/video/`（`useVideoPlayer.ts` 门面 + `useUiVisibility` / `usePlaybackControls` / `useProgressBar` / `useFullscreenPip` / `usePlayerGestures` 五个子 Hook，`VideoPlayerImpl.tsx` 纯渲染）；`components/SearchOverlay.tsx`；`pages/upload/`（`UploadPage` + `UploadAuthGate` / `UploadDropZone` / `UploadSections`、待上传宫格 / 进度环 / 重试 / 队列 Context）。
7. 状态：`theme.tsx`（localStorage + matchMedia + `?theme=` 查询参数 + 写 `<html data-*>`）、`viewer.ts`（设备标识）、`weather.ts` / `weatherProvider.ts`。

**关键实现点**：

- 路由懒加载与 Suspense；路由级 `ErrorBoundary` 捕获渲染异常。
- 手势：Pointer Events 统一鼠标 / 触摸 / 触控笔，`setPointerCapture`；双击判定窗口 320ms、单击延迟 280ms；`usePhotoGestures` 是可脱离 UI 阅读的纯状态机。
- 播放器：`timeupdate` / `loadedmetadata` / `canplay`、`requestPictureInPicture`、Fullscreen API（`fullscreen.ts`）。
- PWA：`web/public/sw.js`（cache-first 静态 / network-first 导航 / API 不缓存）+ `vite.config.ts` 的 `swVersionPlugin` 注入产物指纹，激活新版本时清理旧缓存。
- 弹层：`useDialogFocus(open)` 打开时记录触发元素并聚焦容器、Tab 在弹层内循环、关闭时还原焦点；`SearchOverlay` / `ArchivePanel` 用 `createPortal(..., document.body)` 避免被 `.timeline` 的堆叠上下文与底部 Tab 栏遮挡。
- 构建拆分：`vite.config.ts` 的 `codeSplitting` 拆 react / motion / icons / vendor；`npm run build` = `tsc --noEmit` + Vite。

**样式体系**：

加载顺序由 `main.tsx` 决定，越后优先级越高：

```
tokens.css → base.css → features.css → theme.css → styles-appletv.css
→ styles-apple.css → components.css → styles/orbit.css
```

按路由懒加载的样式（chunk CSS，在该路由首次访问时加载，因此仍排在 `orbit.css` 之后生效）：

- `styles/admin.css`：由 `pages/Admin.tsx` 引入（只作用于管理后台，把后台变量映射到 Orbit 语义色）。
- `styles/upload-orbit.css`：由 `pages/UploadPage.tsx` 引入（上传页第 13 节 + 第 41 节，类名均为 `.upload*` / `.staged*`）。

- `styles/orbit.css` 最后加载，是全站最终覆盖层（按编号小节组织，文件头有章节索引；改样式前先搜这里是否已有覆盖，不要盲目改旧文件）。
- 主题通过 `<html data-theme="dark|light" data-theme-mode data-text-size data-daypart>` 切换；`orbit.css` 开头用 CSS 变量把旧变量映射到双主题。
- 深色「深空影院」/ 浅色「晨光画廊」双主题 + 大字模式；`env(safe-area-inset-*)`、`100dvh`、`backdrop-filter`、`html:has(.viewer)`、`prefers-reduced-motion`。
- 权重是主要陷阱：`html[data-theme='light'] .topbar`（0,2,1）会覆盖 `.viewer > .viewer__topbar`（0,2,0）；`admin.css` 需要与旧规则同等权重并靠加载顺序胜出。样式层叠收敛列在 [`docs/ROADMAP.md`](ROADMAP.md) 技术债中。

---

## 6. 网络、安全与部署

- **口令认证**（`src/service/auth.rs`）：`constant_time_eq` 恒定时间比较防时序侧信道；按 `(角色, IP)` 失败计数与 60s 锁定；会话 token 存内存 HashMap + 12h 过期 + 惰性清理。
- **Cookie**：`HttpOnly` + `SameSite=Lax`（缓解 CSRF）+ HTTPS 时 `Secure`（由 `HttpsRequest` Extension 判断）；兼容 `X-Admin-Password` / `X-Upload-Password` 头供脚本调用。
- **部署模式**（`SHIGUANG_DEPLOY_MODE`）：
  - `public`（默认）：启动强制 `SHIGUANG_ADMIN_PASSWORD` ≥ 8 位；后台 / 上传 / 扫描受口令保护；上传 / 写接口按 IP 限流；默认只监听 `127.0.0.1`；
  - `intranet`：后台 / 上传 / 扫描免口令，限流归零；`/api/admin/session` 返回 `open: true`；`is_admin_request` 只认显式凭据，避免匿名请求绕过设备隐藏过滤。
- **可选访客口令**：`SHIGUANG_VIEWER_PASSWORD` → `Role::Viewer` + `/api/viewer/*` + 前端 `ViewerGate`。
- **写接口同源校验**：非 GET / HEAD 的 `/api/*` 校验 `Origin` / `Sec-Fetch-Site`。
- **路径安全**：上传相对路径规范化（拒绝绝对路径 / `..` / 隐藏目录 / data 目录）、静态资源目录穿越防护、备份归档 `safe_archive_path`。
- **CORS**：默认同源不启用；配置 `SHIGUANG_CORS_ALLOW_ORIGIN` 后 `allow_credentials` + 显式请求头白名单。
- **TLS / HTTP3**（`src/http/tls.rs`、`src/http/http3.rs`）：`rcgen` 自签证书（SAN 含主机名 / 局域网 IP，IP 变化重签）+ `axum-server` rustls；`quinn` / `h3` 把同一个 axum Router 适配到 QUIC，HTTPS 响应带 `Alt-Svc` 升级；`H3RequestBody` 把 RecvStream 适配成 `http_body::Body`。
- **反向代理**（`src/http/client_ip.rs`）：仅 `SHIGUANG_TRUST_PROXY` 白名单内的对端才采信 `X-Forwarded-For` / `X-Forwarded-Proto`，用于真实 IP 限流、Secure Cookie、HSTS。
- **请求链路追踪**（crates/sg-timing + `src/http/router.rs`）：每个请求 `X-Request-Id` + `timing::scope_request` 任务局部上下文；`Step` 守卫在 Drop 时记录 `api::* / service::* / repository::*` 耗时；超过阈值 warn，`RUST_LOG=sg_timing=debug` 可看完整链路；分片上传拆分 `receive_ms`（网络）与 `process_ms`（落盘）。请求级事件（`http.request.completed` / `http.request.slow`）与步骤日志共用同一 target `sg_timing`。
- **隐私**：首页语录会请求一言 / DummyJSON，TV 天气默认使用浏览器定位请求 Open-Meteo（可在「外观与显示」关闭自动天气）；不向第三方发送照片或设备内容。CSP `connect-src` 只放行这三处外域。

---

## 7. 数据库速查

| 表（迁移） | 作用 | 读代码时注意 |
| --- | --- | --- |
| `media`（0001 起，0002~0011 多次加列） | 媒体主表：路径、类型、拍摄时间、本地月日/年、宽高、大小、mtime、哈希、dHash、EXIF/GPS、`proxy_path`、`live_companion_of`、`live_video_path`、`deleted_at`、`trash_path`、`missing_at` | 隐藏过滤、软删、Live Photo 伴生行、代理都靠这里字段；`visible_media_condition` 是查询前提 |
| `media_archive_counts`（0014） | 归档年 / 月计数预聚合表（`taken_local_year, month, count`） | 由 `media` 的 INSERT / UPDATE / DELETE 触发器增量维护（可见性、年月变更、伴生视频、物理删除）；`archive_counts` 直接读表，排除某设备隐藏时减去该设备隐藏条数。旧的归档表达式部分索引 `idx_media_visible_archive` 已随 0014 删除；0015 又删除了被覆盖的冗余索引 `idx_media_tag_tag` / `idx_media_taken_at` / `idx_media_created_at` |
| `tag` / `media_tag` / `media_auto_tag` | 标签定义、媒体-标签关联、自动打标记录 | 浏览者端不暴露「标签」概念，只暴露由标签聚合出来的合集 |
| `collection_meta` | 合集元数据 | 「合集」是标签聚合后的逻辑对象 |
| `auto_collection` | 自动合集（同月同地点、事件簇）与固定 / 忽略标记 | 由 `AutoCollectionService` 标脏重建 |
| `post` / `post_media` | 帖子（草稿 / 发布 / 精选、封面、本地月日）与媒体关联顺序 | 草稿对浏览者 404 |
| `hidden_media` | 设备维度隐藏（viewer_id, media_id, reason） | 后台按原因分组；与软删独立 |
| `family_comment` / `family_reaction` / `family_pick` | 评论、表情回应、家庭片单 | 移除媒体时由 0012 触发器清理孤儿 |
| `post_fts` / `tag_fts` / `collection_meta_fts` | FTS5 trigram 全文索引 | `service/search.rs` 走 FTS，<3 字符回退 LIKE |
| `_sqlx_migrations` | sqlx 迁移版本 | 备份清单的 `schema_version` 取自这里，用来拒绝旧程序恢复新库 |

- 回收站不是独立表：`media.deleted_at` + `trash_path`（文件在 `data/trash/` 的相对路径），超期由清理任务处理。
- 显示代理：`data/proxies/{id%256}/{id}.v4.jpg|.v4.mp4`，路径记在 `media.proxy_path`。
- 运行时 `sqlx::query*` / `query_as` + `FromRow`（不使用编译期 `query!` 宏，构建不依赖 `DATABASE_URL`）；启动 `quick_check`、迁移前快照、运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint、单实例文件锁。

---

## 8. 关键文件地图

| 想改什么 | 先看这里 |
| --- | --- |
| 环境变量 / 部署模式 / 口令校验 | `src/core/config.rs`、`.env.example` |
| 启动顺序 / 后台任务 / HTTPS 启动 / 启动横幅 | `src/bootstrap/`（`banner.rs`）、`src/main.rs` |
| 路由表 / 统一响应 / 错误码 | `src/http/router.rs`、`src/api/mod.rs`、`src/api/response.rs`、`src/core/error.rs` |
| 服务装配（新增 Service 从这里接） | `src/core/state.rs` |
| 媒体列表 / 详情 / 缩略图 / 原文件 / Range | `src/api/media.rs`、`src/service/media.rs`、`src/repository/media/`、`src/utils/stream.rs` |
| 上传（流式 / 分片 / 秒传 / 配额） | `src/api/upload/`（`session` 鉴权 / `direct` 直传 / `chunk` 分片）、`src/service/upload/` |
| 扫描 / 监听 / 跳过规则 | `src/service/scanner/`（`scan.rs` 全量 + 增量扫描）、`src/service/watcher.rs`（事件路径 → 增量扫描） |
| 缩略图 / 代理 / 活图 | `src/service/thumbnail.rs`、`src/service/proxy/`、`src/service/live/`、`src/client/ffmpeg.rs` |
| 认证 / 会话 / 限流 / 代理 IP / TLS / HTTP3 | `src/service/auth.rs`、`src/service/rate_limit.rs`、`src/api/admin/mod.rs`、`src/http/{tls,http3,client_ip}.rs` |
| 后台各页面接口 | `src/api/admin/{tags,auto_tag,collections,posts}.rs`、`src/api/admin/data/`（`hidden_trash` / `backups` / `media_health`） |
| 数据库结构 / 查询 / 迁移 | `migrations/`、`src/repository/` |
| 备份 / 恢复 | `src/service/backup/{mod,archive,restore}.rs` |
| 首页时间轴 / 详情 / 上传 / 后台 / TV / 一起看 | `web/src/pages/{Timeline,MediaDetail,UploadPage,Admin,TvPage,WatchPage}.tsx` 及对应子目录；一起看：`src/service/watch.rs`、`src/api/watch.rs`、`web/src/hooks/useWatchRoom.ts`、`web/src/watch.ts` |
| 主题 / 显示设置 / 样式 | `web/src/theme.tsx`、`components/DisplaySettings.tsx`、`styles/orbit.css`、`styles/admin.css`（随 Admin 懒加载）、`styles/upload-orbit.css`（随 UploadPage 懒加载）、`styles/watch.css`（随 WatchPage / TvPage 懒加载） |
| API 封装 / 类型 | `web/src/api/client.ts`、`api/*.ts`、`api/types/` |
| PWA | `web/public/sw.js`、`web/public/manifest.webmanifest`、`web/vite.config.ts` |

---

## 9. 测试、构建与发布

- **后端单测**（95 项）：写在对应模块的 `#[cfg(test)] mod tests` 中（`stream.rs`、`http/conditional.rs`、`utils/date.rs`、`config.rs`、`auth.rs`、`timing.rs`、`bootstrap/banner.rs`、`upload/tests.rs`、`proxy/tests.rs`、`auto_tag/tests.rs`、`post/tests.rs`、`backup/{archive,restore}.rs` 等）。
- **后端集成测试**（37 项）：`tests/api/*.rs`，用 `router::build_router(state)` + `tower::ServiceExt::oneshot` 直接打路由（不起 TCP）；`tests/api/common.rs` 提供 `test_config`（基于 `Config::for_test`）、`setup`、`request`、`send_json`、`wait_scan`、`wait_proxy_ready`。`robustness.rs` 覆盖 Range / 条件请求 / 安全头 / 损坏备份 / 重定位穿越 / 并发回收站 / 响应式缩略图；`incremental.rs` 覆盖增量扫描的新增 / 修改 / 删除 / 恢复 / 改名；`archive_counts.rs` 覆盖归档预聚合表触发器在新增 / 软删 / 恢复 / 年月变更 / Live 伴生 / 物理删除 / 设备隐藏下的计数一致性；`schema.rs` 校验 0015 删除的冗余索引与保留的关键索引。缺少 `tools/ffmpeg` 时，需要转码的测试自动跳过。**新增 `Config` 字段时需同步** `Config::for_test`（`src/core/config.rs`），测试里需要改个别字段用 `Config::for_test_with`，不再手写整份结构体字面量。
- **前端单测**（16 个文件 70 项）：Vitest + jsdom + Testing Library（Hook / 组件测试，文件顶部写 `// @vitest-environment jsdom`）；覆盖偏好读写、下拉刷新、多选批量操作、上传队列、无限滚动 Hook（`useCursorPager` 公共实现）、播放器 Hook / 组件、api client、上传传输规则、sha256、布局计算、weather、format 等。`npm run test:coverage` 生成覆盖率报告。
- **E2E**（Playwright 冒烟 5 条 + 视觉回归 7 张）：`web/e2e/smoke.spec.ts` 覆盖主流程；`web/e2e/visual.spec.ts` 对首页深/浅、详情、TV、上传、后台、移动端首页做 `toHaveScreenshot` 对比（固定时钟 / `Math.random` / 外部请求拦截 / 夹具 PNG 内嵌固定 EXIF 拍摄时间 2099-12-31；新入库横幅来源文案用 mask 屏蔽；基线按 Playwright 规则带平台后缀，仓库只提交 `-linux`）。`webServer` 启动真实 debug 二进制（`SHIGUANG_WEB_MODE=static` 指向 `web/dist`，临时目录 `web/e2e/.tmp/`，夹具 PNG 由脚本合成）；`E2E_EXTERNAL_SERVER=1 E2E_BASE_URL=...` 可连接外部已启动的服务（如用 Linux 容器生成 `-linux` 基线）。
- **Lint**：前端 `npm run lint`（Biome：lint + 格式 + import 排序）；后端 `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings`；依赖审计 `cargo audit`（忽略项见 `.cargo/audit.toml`）与 `npm audit --omit=dev --audit-level=high`。
- **构建**：`npm run build` = `tsc --noEmit` + Vite；Vite 插件给 `dist/sw.js` 写入产物指纹；Rust release 开启 `lto = "thin"` / `codegen-units = 1` / `strip`，`rust-embed` 把整个 `web/dist` 编进二进制（首次约 4 分钟）。
- **发布**：推送 `v*` tag 时 `.github/workflows/release.yml` 自动构建 Windows x64 / Linux x64 / macOS aarch64 / macOS x86_64 压缩包并发布到 GitHub Releases（校验 tag 与 `Cargo.toml` version 一致）；本地也可 `cargo build --release` 后复制 `target/release/shiguang(.exe)`（运行中占用时用 `CARGO_TARGET_DIR=target2`）。
- **CI**：`.github/workflows/ci.yml`——Ubuntu 全量（前端 lint / test / coverage / build → Rust fmt / clippy / test → E2E → npm audit + cargo audit）、Windows（clippy + test）、MSRV（1.100.1 `cargo check --all-targets`）；`.github/dependabot.yml` 每周检查依赖更新。
- **性能基准**：`cargo run --release --example bench_queries -- 1000000 20` 生成 100 万条合成媒体并测高频查询（时间轴、归档、那年今日、邻居、今天新增）耗时与查询计划（小规模可用 `100000`）。`archive_counts` 走 `media_archive_counts` 预聚合表，查询耗时与媒体总量无关（100 万条约 0.1ms）。

---

## 10. 常见陷阱

- **CSS 权重 / 加载顺序**：`orbit.css` 最后加载，浅色覆盖先查是否已有规则命中 `.topbar` 这类宽选择器；`admin.css` / `upload-orbit.css` 随对应路由懒加载（仍排在 `orbit.css` 之后生效）。
- **新增 `Config` 字段**：同步 `Config::for_test`（测试默认值）；测试里改个别字段用 `Config::for_test_with`，不要复制整份结构体字面量。
- **迁移不可修改**：已发布库跑过 0001~0015，只能新增 0016。
- **索引选择**：时间轴相关查询显式 `INDEXED BY idx_media_visible_taken`，并把 `(taken_at = ? AND id > ?)` 写成行值比较 `(taken_at, id) > (?, ?)`——否则 SQLite 会偏好 `idx_media_live_companion` + 临时 B 树排序（10 万行约慢一个数量级）。归档统计不走大表扫描，读预聚合表 `media_archive_counts`（写入时由触发器维护，新增计数逻辑记得同步检查 `migrations/0014` 的触发器条件）。
- **内网模式的隐藏过滤**：`is_authenticated(Admin)` 在 intranet 恒为 true，判断后台预览必须用 `has_explicit_credentials`。
- **public 模式启动失败**：检查 `.env` 的 `SHIGUANG_ADMIN_PASSWORD` 是否 ≥ 8 位；局域网免口令用 `SHIGUANG_DEPLOY_MODE=intranet`。
- **Windows 路径**：跳过规则用规范路径比较；在 `web/` 下误启动会自动回退上级目录。
- **exe 被占用**：运行中的 `shiguang.exe` 锁文件，发布构建用 `CARGO_TARGET_DIR=target2`。
- **临时验证**：把 `SHIGUANG_MEDIA_DIR` / `SHIGUANG_DATA_DIR` 指向系统临时目录副本，验证后清理，不要动真实 `data/` 与 `uploads/`。

---

## 11. 术语表

| 术语 | 含义 |
| --- | --- |
| 拾光 / Orbit | 项目名 / 视觉体系名（深空影院 dark + 晨光画廊 light 双主题） |
| 浏览者 / 整理者 | 普通看照片的人（无登录）/ 后台上传整理的人（admin） |
| 隐藏（Hide） | 「不再显示这张」：按设备 `X-Viewer-Id` 生效，不删原文件，后台可恢复 |
| 回收站（Trash） | 软删除：`deleted_at` 标记 + 原文件移到 `data/trash/`，默认保留 30 天 |
| 代理（Proxy） | HEIC / HEVC / 不兼容视频 / 最长边 >3840 大图的浏览器显示版本（3840px JPEG / 最高 4K H.264 MP4），原文件不变 |
| 秒传 / 预检查哈希 | 上传前在浏览器算 SHA-256 调 `/api/upload/check` 命中已有内容则免传；仅安全上下文且 ≤24MB 启用 WebCrypto |
| Live Photo / 伴生视频 | iOS 实况照片的配对视频行或 Android Motion Photo 提取出的视频 |
| 自动合集 | 按标签 / 时间地点自动生成的合集，可固定或忽略 |
| 统一信封 | 所有 JSON 响应 `{code, message, data}`；二进制接口除外 |
| 部署模式 | `SHIGUANG_DEPLOY_MODE=public|intranet`（见 `DEPLOYMENT.md`） |
| 实例锁 | `data/locked` 文件独占锁，防止两个进程同时写同一数据目录 |
