# 拾光（shiguang）项目学习指南

> 面向想自己读懂、改得动、讲得清这个项目的你。按「跑起来 → 跟一条请求 → 读数据 → 读媒体管线 → 读前端 → 读样式 → 读网络与安全 → 测试发布」的路线走，配合每一站的自测问题检查掌握程度。
>
> 配套文档：`README.md`（项目概览 / 快速开始）、`docs/CONFIGURATION.md`（环境变量 / API 摘要 / 已知限制）、`DEPLOYMENT.md`（部署运维）、`PROGRESS.md`（当前状态 / 约定 / 验证记录）。

---

## 0. 项目全景（先记这张地图）

**一句话**：一个单二进制的本地 / 家庭回忆流服务——Rust 后端（axum + SQLite + ffmpeg CLI）托管编译进 exe 的 React 前端，负责扫描照片视频、生成缩略图 / 代理、时间轴浏览、相册整理、家庭互动、上传与 TV 播放。

```
浏览器 / 手机 PWA / TV
        │  HTTP 8787 (明文)   HTTPS 8443 (HTTP/1.1 + HTTP/2)   UDP 8443 (HTTP/3/QUIC)
        ▼
┌────────────────────────── shiguang.exe（Rust）──────────────────────────┐
│ bootstrap.rs  启动：日志/配置 → 实例锁 → SQLite 检查/迁移 → 后台任务 → 监听 │
│ router.rs     /api → api::router；其余 → 内嵌前端(web/dist) + SPA fallback   │
│ api/          handler：解析参数 → 调 service → 统一信封 {code,message,data} │
│ service/      业务：认证 / 上传 / 扫描 / 代理 / 活图 / 备份 / 互动 / 打标…    │
│ repository/   SQL：只在这里写 SQL，所有查询带 visible_media_condition        │
│ client/       ffmpeg / ffprobe 子进程封装                                  │
│ models/       serde 数据结构（API 入参/出参、领域对象）                       │
└─────────────────────────────────────────────────────────────────────────┘
        │                              │
        ▼                              ▼
  data/shiguang.db (SQLite WAL)   媒体目录（原始照片/视频，不可改）
  data/thumbs/ proxies/ live/     tools/ffmpeg/ffmpeg.exe
  data/trash/ backups/ tls/
```

**前端**（`web/`）：React 19 + TypeScript + Vite 8 + react-router 7 + motion + lucide-react，无 UI 组件库，全部自研样式（`web/src/styles/` + 根目录 `styles-*.css`；`styles/orbit.css` 倒数第二加载，`styles/admin.css` 最后加载专属管理后台），PWA 用自写 Service Worker。

**分层铁律**（改动前必须遵守，见 `PROGRESS.md` 约定）：

- `api`（不写 SQL）→ `service`（业务）→ `repository`（只写 SQL）；
- 浏览者端不出现「标签 / 整理」概念；
- 原文件不可改：上传原字节落盘，派生文件只写 `data/` 下的 thumbs / proxies / live / trash；
- 已发布的迁移 `migrations/*.sql` 不可修改，只能新增；
- `data/`、`uploads/` 是真实用户数据，**不要删**。

---

## 1. 十分钟把项目跑起来（并知道怎么调试）

```bash
# 0) Docker 部署（推荐给长期运行 / 公网）：见 DEPLOYMENT.md 第 5.5 节
#    docker compose up -d --build

# 1) 只改前端样式/页面时（最快循环）
cd web && npm install && npm run build     # 产物在 web/dist
cd .. && SHIGUANG_WEB_MODE=static ./shiguang.exe   # PowerShell: $env:SHIGUANG_WEB_MODE="static"; .\shiguang.exe
#    static 模式运行时直接读 web/dist，改完前端只需 npm run build，不必重编译 Rust

# 2) 改 Rust 时
cargo run                                  # debug 构建下 rust-embed 读磁盘 web/dist（先 build 一次前端）
# 或完整发布
cd web && npm run build && cd .. && cargo build --release && cp target/release/shiguang.exe ./shiguang.exe

# 3) 一键检查
powershell -File tools/check.ps1           # fmt + clippy + cargo test + npm test + npm build
```

**调试开关**：

| 手段 | 用法 |
| --- | --- |
| 日志 | `RUST_LOG=shiguang=debug`（开发）/ `shiguang=info`（默认）；`SHIGUANG_LOG_FORMAT=json`；`SHIGUANG_LOG_FILE=data/logs/shiguang.log` |
| 前端独立调试 | `cd web && npm run dev`（Vite 5173，`/api` 代理到 `127.0.0.1:8787`，可用 `VITE_PROXY_TARGET` 改） |
| 主题 / 时段预览 | URL 加 `?theme=light|dark|system`、`?daypart=morning|day|night|dusk` |
| 临时数据验证 | 设 `SHIGUANG_MEDIA_DIR` / `SHIGUANG_DATA_DIR` 指向 `%TEMP%` 下的副本，用完删除，**别动真实 data/** |
| 单实例锁 | `data/locked` 文件独占锁；验证时起第二个实例会报错，这是正常的 |

---

## 2. 推荐学习路线（按顺序读，每站都有「读什么 / 学什么 / 练什么」）

### 第 0 站：先当用户（30 分钟）

把首页、详情、家庭、上传、`/admin`、`/tv` 各走一遍，重点记住：

- 首页网格 → 点卡片进 `/media/:id`（媒体详情，不是弹窗）；
- 详情页：桌面右侧信息/互动侧栏、手机底部操作条、照片双击放大 / 单击沉浸 / 左右滑动切换；
- 手机底部 4 Tab、PC 顶栏（搜索、年月跳转、网格密度、外观）；
- 上传页：选择文件 → 暂存宫格 → 上传 → 最小化进度卡；
- 后台 8 个 Tab：待整理 / 自动打标 / 时间轴 / 帖子 / 合集与标签 / 被隐藏 / 自动合集 / 数据。

> 目的：之后读到任何代码，你都知道它在页面上的哪一块。

### 第 1 站：启动链路（先读 5 个文件）

**阅读顺序**：

1. `src/bootstrap.rs`（约 580 行）+ `src/main.rs`（8 行入口）：`main.rs` 的 `#[tokio::main]` 只调用 `shiguang::bootstrap::run()`；`run()` 按步骤编排 `init_tracing → init_crypto → load_config → prepare_data_dir → apply_pending_backup → open_database → build_state → build_app → bind_http → start_extra_servers → serve → shutdown_gracefully`，每个初始化 / 收尾（日志、配置、实例锁与目录检查、待恢复备份、数据库连接 / 完整性检查 / 迁移、服务装配与启动期后台任务、路由、监听、HTTPS/HTTP3 + 备份调度 + 数据库周期维护、优雅退出）都封装成独立函数；退出时 `wait_background_idle` → `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`（Windows 控制台关闭 / 注销 / 关机事件也会触发，缩短后台等待窗口）。
2. `src/core/config.rs`（约 500 行）：所有环境变量集中在这里。注意 `SHIGUANG_DEPLOY_MODE`（intranet/public）和 public 模式下的口令校验、内网模式把限流归零；`find_tool` 如何找 ffmpeg；`SHIGUANG_SLOW_STEP_MS` / `SHIGUANG_SLOW_REQUEST_MS` 控制慢步骤 / 慢请求告警阈值。
3. `src/core/state.rs`：Composition Root。`Services::new` 按依赖顺序手动 new 出 repo → 工具 → service，是理解整张依赖图最快的地方。
4. `src/http/router.rs`：`build_router` 挂 `api::router`、SPA fallback、`TraceLayer`、`CompressionLayer`（br/gzip）、`request_context`（X-Request-Id + 请求耗时日志 + `timing::scope_request` 任务局部追踪上下文）、`security_headers`（CSP 等）、CORS 可选层（带凭据）；`WebAssets` 用 `rust-embed` 在 release 内嵌 `web/dist`，嵌入资源零拷贝 + 内容 ETag/304（static 模式按 mtime+size）。
5. `src/core/error.rs` 与 `src/api/response.rs`：统一错误 `AppError` → HTTP 状态 + 5 位业务码 + `{code,message,data:null}`；成功 `{code:0,message:"ok",data}`。
6. `src/utils/timing.rs`（约 150 行）：请求链路耗时追踪——`scope_request` 用 `tokio::task_local!` 把 `request_id` 与慢步骤阈值带进后续 async 调用，`Step` 在 Drop 时输出结构化日志 `event = step.completed / step.slow`（字段 `step / duration_ms / duration_us / threshold_ms / request_id`，默认 debug；超过阈值 warn）；`RequestStarted` 由 `request_context` 注入请求扩展，供 handler 拆分网络接收与业务处理耗时。

**要掌握的知识点**：

- `#[tokio::main]` 与异步运行时；`Arc<Config>`、`Arc<Services>` 共享状态；
- axum 0.8 路由、nest、`State` 提取器、中间件 `middleware::from_fn_with_state`、`Router::layer` 顺序（越靠外的 layer 越后执行响应）；
- 为什么用 `into_make_service_with_connect_info::<SocketAddr>()`（需要对端 IP 做限流 / 锁定）；
- `rust-embed` 的 debug/release 差异；SPA fallback 为什么只对「最后一段不含 `.`」的路径回退 `index.html`。

**自测**：

- 从 `bootstrap.rs` 找到 `Services::new` 一共构造了哪些 service？哪个 service 持有 `SqlitePool`？
- 一次 `GET /api/nope` 返回什么？为什么不会落到 `index.html`？
- `SHIGUANG_DEPLOY_MODE=intranet` 与 `public` 在启动阶段分别做了什么？

### 第 2 站：跟着一条请求走（核心：`api` → `service` → `repository`）

**选一条最典型的链路**：`GET /api/media/{id}`。

1. `src/api/media.rs::detail`：取 `viewer`（`X-Viewer-Id`）与 `is_admin_request`，调 `MediaService::get_for_viewer`。
2. `src/service/media.rs::get_for_viewer`：取行 → 若未隐藏则查 `hidden_for`（隐藏记录 + Live Photo 伴生跟随）→ 查帖子引用 → 查 Live Photo 伴生视频 → 组装 `MediaDetail`。
3. `src/repository/media/queries.rs`：看 `exclude_viewer` 如何把隐藏过滤写进 SQL（`NOT IN (SELECT media_id FROM hidden_media WHERE viewer_id = ?)`），以及游标分页 `(taken_at, id) < (?, ?)` 的 `limit + 1` 判断是否还有下一页。
4. 再横向看 `src/api/mod.rs` 的路由表：浏览者只读、写路由统一挂 `write_rate_limit`、`/admin` nest、`/upload` nest、`/api` 自己的 JSON 404 fallback。

**要掌握的知识点**：

- axum handler 签名：`State`、`Path`、`Query`、`Json`、`HeaderMap`、`Option<Extension<...>>`；
- 统一响应与错误转换：为什么 handler 返回 `ApiResult<T>`，`AppError` 如何 `IntoResponse`；
- 游标分页为什么要按「排序键 + id」双游标（时间相同的照片不会漏 / 重）；
- 设备维度隐藏：`X-Viewer-Id` 存在 localStorage（`web/src/viewer.ts`），后端只把它当一个字符串过滤条件；
- 限流中间件 `src/service/rate_limit.rs` 固定窗口计数 + 内存 HashMap（为什么 >10000 时要清理）。

**自测**：

- 被当前设备隐藏的照片在 `GET /api/media/{id}`、`/thumb`、`/file` 上分别怎么处理？
- 内网模式为什么不能让 `is_admin_request` 直接返回 true？（提示：`has_explicit_credentials` 与隐藏过滤）
- 新增一个只读接口需要改哪几处？（api 路由 → handler → service → repository → models）

### 第 3 站：数据库与迁移

**读什么**：`migrations/0001_init.sql`（先看总表结构），再按编号浏览后续迁移；`src/repository/db.rs`（连接池、PRAGMA、`quick_check`、`migrate`、`optimize`、`checkpoint`、`spawn_maintenance` 周期维护）；各 `repository/*.rs` 中的 SQL。

**要掌握的知识点**：

- SQLite WAL 模式、busy_timeout、外键、`PRAGMA optimize`、单实例文件锁的配合；
- 为什么不用 `sqlx::query!` 编译期宏（构建不依赖 DATABASE_URL），而是运行时 `query_as` + `FromRow`；
- `visible_media_condition`：软删除 `deleted_at IS NULL` + 隐藏伴生视频 `live_companion_of IS NULL`，所有浏览查询都要带；
- 索引与迁移不可修改（`0012_perf_indexes.sql` 等）；FTS5 trigram 全文搜索（`service/search.rs` + `discover.rs` 的短词回退 LIKE）；
- 事务：上传配额预留、备份恢复、批量打标签、删除/回收站。

**练习**：用任意 SQLite 工具打开 `data/shiguang.db`（只读！），执行 `SELECT name FROM sqlite_master WHERE type='table';`，对照迁移画出 media / tags / collections / posts / interactions / hidden 的关系。

### 第 4 站：媒体管线（本项目最有特色的部分）

按数据流读，不按目录读：

1. **扫描**：`src/service/scanner/mod.rs`（任务状态机、`try_start` / `ensure_scan_soon`、panic 隔离、pending 补扫）→ `scanner/scan.rs`（遍历、开始一次载入 path → 媒体行索引、增量判定、入库、断点续跑）→ `scanner/paths.rs`（跳过规则：data/target/web/node_modules/隐藏目录/前端项目目录）→ `scanner/pairing.rs`（Live Photo 配对与缺失巡检）。
2. **元数据**：`src/service/metadata.rs`（EXIF 拍摄时间 / 方向 / GPS，`kamadak-exif`）、`hash.rs`（SHA-256 / 文件哈希 + 上传 → 扫描共享 `KnownHashes` 缓存，刚上传文件不重复整读）。
3. **缩略图**：`src/service/thumbnail.rs` + `src/client/ffmpeg.rs`（`make_display_jpeg` 统一解码 → EXIF 转正 → 缩放 → JPEG；常见格式走 image crate，HEIC/视频回退 ffmpeg，视频优先取第 1 秒再回退第 0 帧；按需生成 + singleflight；解码宽高 20k / 内存 256MB 上限 + 4 路并发）。
4. **显示代理**：`src/service/proxy/mod.rs`、`cache.rs`（HEIC/HEIF、非浏览器兼容视频、以及**最长边 > 3840 的大图** → 浏览器显示代理：大图/HEIC 输出 3840px JPEG（普通大图走 image crate + EXIF 方向，不依赖 ffmpeg；GIF 保留原样），视频输出 v4 H.264 MP4（最高 3840×2160）；失败冷却 `force=1`；LRU 按缓存上限清理；并发限制 + `FfmpegClient` 全局并发预算）。
5. **Live Photo**：`src/service/live/`（iOS 配对伴生行 + Android Motion Photo 提取）。
6. **上传**：`src/api/upload.rs`（multipart 逐 `field.chunk()` 流式落盘，**不整块读内存**；魔数校验；SHA-256；重复内容复用；配额预留 `QuotaReservation` 的 Drop 释放）→ `src/service/upload/`（`mod.rs` 并发信号量 + 限流 + 配额，`chunk.rs` 4MB 分片会话持久化到 `data/upload-sessions/`、per-session 锁、偏移校验 / 幂等重传 / 409 冲突、断点续传，`paths.rs` 路径穿越/魔数，`files.rs` 临时文件，`pending.rs` 秒传哈希）。
7. **文件服务**：`src/api/media.rs` 的 `thumb/file/view/live/prepare` + `src/utils/stream.rs`（RFC 9110 Range 单段解析）+ `tokio_util::ReaderStream` 流式发送 + ETag / 304 + `If-Range`（版本不一致退回 200 完整内容）+ 206 / 416。
8. **自动整理**：`src/service/auto_tag/`（GPS 地点 + 同天事件聚类）、`auto_collection.rs`、`similar.rs`（dHash 汉明距离）、`search.rs`。

**要掌握的知识点**：

- 扫描「幂等」：同一文件重复扫描凭什么不重复入库（路径 + mtime + size + 内容哈希）；
- 文件监听 `notify` 的 600ms 静默 / 3s 上限防抖，watcher 线程必须保活（`std::thread::park`）；
- ffmpeg 子进程参数与超时 / 取消；代理 v4 规格（H.264 High、level 自适应、30fps、≤3840×2160）；
- HTTP Range：`Accept-Ranges`、`Content-Range`、`206 Partial Content`、`416 Range Not Satisfiable`（视频拖进度条的基础）；
- 并发控制：`tokio::sync::Semaphore`、`Mutex`、`DashMap`?（本项目用 `Mutex<HashMap>` + 清理策略）；
- 大文件上传为什么必须流式（`field.chunk()`），分片续传的 offset 一致性与原子改名；
- 前端上传为什么必须有超时 / 停滞看门狗（小文件 XHR 30s、分片 120s 无进度、complete 5 分钟）与「重新 init 对齐服务端偏移」的续传策略——没有超时的请求会永久挂起整个 worker；
- 请求链路耗时追踪：`src/utils/timing.rs` 的 `Step` 守卫与 `shiguang::timing` 日志目标。

**自测**：

- 上传一个 100MB 视频，数据从浏览器到最终文件依次经过哪些函数、写了哪些临时文件？
- 为什么删照片是「移入 trash + 设 deleted_at」而不是直接 unlink？哪些地方查询要排除它们？
- 视频播放拖到 30 秒处，浏览器发了什么请求，后端怎么回？
- 一张 4032×3024 的手机照片为什么 `view_state` 可能是 `pending`？它最终由谁生成、以多大尺寸显示？原图还能从哪里下载？（提示：>3840 大图显示代理；`/file`）

### 第 5 站：前端架构

**阅读顺序**：

1. `web/src/main.tsx`：Provider 嵌套（ThemeProvider → ToastProvider → MotionConfig → ErrorBoundary → App）+ 10 个 CSS 引入顺序（`orbit.css` 后还有 `admin.css`）+ SW 注册。
2. `web/src/App.tsx`：路由表（`/tv` 独立；其余在 `MainShell` 的 HideProvider 内，并用按 `location.pathname` 重置的 `RouteBoundary` 包住 Suspense + Routes；页面用 `lazy` 按需加载）。
3. `web/src/api/client.ts`：`apiRequest` 统一 fetch（`cache: 'no-store'`、超时 AbortController、拆信封、抛 `ApiError`；`VITE_API_BASE` 跨域部署时 `credentials: 'include'`）、`apiGet` 并发去重（inflight map）、`apiUrl`。上传请求不走这里：`api/upload.ts` 全部走 XHR（小文件 30s、分片 120s 无进度停滞看门狗；分片先 `arrayBuffer()` 转内存 Blob 规避 iOS Safari 对 `File.slice()` 请求体不触发 onload 的问题），队列与执行状态在 `pages/upload/UploadQueueContext.tsx` 挂在 `ViewerGate` 外层，详见 `pages/upload/transfer.ts`。
4. `web/src/api/types/`：与后端 `models/` 对应的 TS 类型；`api/*.ts` 按业务域封装。
5. `web/src/hooks/`：`useInfiniteMedia` / `useInfiniteFeed`（分页、取消、去重）、`useViewUrl`（轮询 `/view` 准备状态）、`useCurrentWeather`、`useScrollRestoration`、`useMediaQuery`。
6. 页面：`pages/Timeline.tsx`（虚拟滚动 `@tanstack/react-virtual`、网格密度、多选、下拉刷新、Hero、内容架）+ `pages/timeline/layout.ts`（纯函数布局，有单测）；`pages/MediaDetail.tsx` + `mediaDetail/usePhotoGestures.ts`（手势状态机：双击放大 / 拖动平移 / 滑动切换 / 单击沉浸，鼠标 vs 触摸分支）+ `mediaDetail/parts.tsx`。
7. 组件：`components/video/useVideoPlayer.ts`（自研控制条逻辑：进度、倍速、音量、画中画、全屏、快捷键）、`InteractionPanel.tsx`、`HideProvider.tsx`、`SearchOverlay.tsx`（毛玻璃搜索浮层，Portal 挂 body、`useDialogFocus`）、`ui/{Sheet,ActionSheet,Toast,useDialogFocus}.ts(x)`；`pages/timeline/ArchivePanel.tsx`（年份轨道 + 月份密度热力格 + 骨架屏，Portal 挂 body）；`pages/upload/UploadSections.tsx` + `useUploadQueue.ts`（待上传宫格 / 进度环 / 重试失败项）。
8. 状态：`theme.tsx`（localStorage + matchMedia + `?theme=` 查询参数 + 写 `<html data-*>`）、`viewer.ts`（设备标识）、`weather.ts` / `weatherProvider.ts`。

**要掌握的知识点**：

- React 19 函数组件 + hooks 依赖数组；自定义 hook 抽离逻辑（`usePhotoGestures` 几乎是纯状态机，可脱离 UI 阅读）；
- `useEffect` 清理（取消请求、清 timer、解绑事件）；StrictMode 双执行下的幂等；
- 路由懒加载与 Suspense；`ErrorBoundary` 捕获渲染异常；
- 虚拟列表原理（只渲染视口附近 item，滚动容器 + 测量高度）；
- 无限滚动游标协议（`next_cursor` 原样带回）；
- Pointer Events 统一鼠标 / 触摸 / 触控笔；`setPointerCapture`；双击判定窗口 320ms、单击延迟 280ms；
- Canvas / Media APIs：`VideoPlayer` 的 `timeupdate`/`loadedmetadata`/`canplay`、`requestPictureInPicture`、Fullscreen API（`fullscreen.ts`）；
- PWA：`web/public/sw.js`（cache-first 静态 / network-first 导航 / API 不缓存）+ `vite.config.ts` 的 `swVersionPlugin` 注入指纹清理旧缓存；
- 上传前后的浏览器细节：安全上下文 ≤24MB 用 WebCrypto 做秒传预检查（其余跳过，不在主线程跑 JS 哈希）；`continue adding` 等文件 input 要在打开选择器前清空 `value`（不能在 `onChange` 里立刻清空，否则 iOS Safari 的 File 引用失效）；iOS 相册导出多个视频时 `input.files` 可能延迟到达，需要轮询 + 180s 兜底；
- Portal 与堆叠上下文：`.timeline` 的 `z-index: 1` 会创建堆叠上下文，浮层若留在里面会被 `.mobile-tabbar`（z-index: 80）盖住——`SearchOverlay` / `ArchivePanel` 用 `createPortal(..., document.body)` 解决；
- 弹层焦点管理：`useDialogFocus(open)` 打开时记录触发元素并聚焦容器、Tab 在弹层内循环、关闭时还原焦点。

**自测**：

- 在照片详情页双击放大后拖动，`usePhotoGestures` 里哪些状态变化？切换下一张时为什么要 `resetGestures`？
- 首页返回时怎么恢复滚动位置？
- 为什么 `apiGet` 要合并相同路径的并发请求？什么情况下不合并？
- 搜索浮层和年月面板为什么要用 Portal 挂到 `document.body`？
- 上传页为什么对超过 24MB 的视频不再计算客户端 SHA-256？秒传与去重还成立吗？

### 第 6 站：样式体系（读 CSS 的正确姿势）

**加载顺序**（`main.tsx` 决定，越后优先级越高，同权重后写覆盖先写）：

```
tokens.css → base.css → features.css → theme.css → styles-appletv.css
→ styles-weather.css → styles-apple.css → components.css → styles/orbit.css
→ styles/admin.css
```

- **`orbit.css` 倒数第二加载**，是全站的最终覆盖层（约 9000 行，按编号小节组织，新增 37~41 节：搜索与年月跳转毛玻璃、TV 稳定性修复、搜索浮层 2.0 材质、上传页 2.0 等；改样式前先搜这里是否已有覆盖，不要盲目改旧文件）。
- **`admin.css` 最后加载**，只作用于管理后台（`.admin-shell*` / `.admin-gate*`）：把后台的 `--ad-*` 变量映射到 Orbit 语义色（深色深蓝底 + 琥珀 / 浅色白底 + 苹果蓝），覆盖侧栏 / 顶栏 / 卡片 / 按钮 / 表格 / 数据页 / 登录页；后台视觉调整优先改这里（需用 `!important` 压过旧的 `html[data-theme] .admin-*` 覆盖）。
- 主题通过 `<html data-theme="dark|light" data-theme-mode data-text-size data-daypart>` 切换；`orbit.css` 开头用 CSS 变量把「旧变量 → 深空影院 / 晨光画廊」映射，旧样式自动适配浅色。
- 选择器权重是踩坑重灾区：`html[data-theme='light'] .topbar`（0,2,1）会覆盖 `.viewer > .viewer__topbar`（0,2,0），并且 `!important` 会把模糊 / 描边 / 阴影带到详情页顶栏——这就是「浅色详情页顶栏可见」的根因（修复见 orbit.css 第 46 节）。
- 同理：orbit.css 旧后台章节里有 `html[data-theme='dark'] .admin-shell { --ad-card: ... }` 这种更高权重的变量块，`admin.css` 里必须用同等权重（`.admin-shell, html[data-theme='dark'] .admin-shell`）并放在后面加载才能覆盖；浅色主题的 `.archive-month.has-items`（0,3,1）也比 `.archive-month.is-active`（0,2,0）权重高，激活态要用 `.has-items.is-active` 组合选择器才压得住。
- 布局细节：`env(safe-area-inset-*)` 适配刘海屏；`100dvh`；`backdrop-filter` 做毛玻璃（浅色液态玻璃是白色多层渐变 + 高模糊 + 高饱和 + inset 高光）；`html:has(.viewer)` 隐藏底部 Tab；`prefers-reduced-motion` 由 `MotionConfig reducedMotion="user"` 处理。

**练习**：用 DevTools 打开详情页，切 `data-theme` 为 light/dark，观察 `.viewer__topbar` 的 Styles 面板里哪些规则生效、被谁覆盖。

### 第 7 站：网络、安全与部署

**读什么**：`src/service/auth.rs`、`src/api/admin/mod.rs`（`require_admin` 中间件 + `login/logout/session`）、`src/api/upload.rs`（`require_upload`）、`src/api/scan.rs`、`src/http/router.rs`（安全头、CORS、压缩、请求耗时日志）、`src/utils/timing.rs`（请求链路耗时追踪）、`src/http/tls.rs`（自签证书生成 + SAN 含主机名 / 局域网 IP，IP 变化重签）、`src/http/http3.rs`（h3 + quinn 把同一个 axum Router 适配到 QUIC，`H3RequestBody` 把 RecvStream 适配成 `http_body::Body`）、`src/core/config.rs`（部署模式）。

**要掌握的知识点**：

- 口令认证：`constant_time_eq`（恒定时间比较防时序侧信道）、按 `(角色, IP)` 的失败计数与 60s 锁定、会话 token（随机 256bit 风格 uuid 拼接）存内存 HashMap + 12h 过期 + 每 5 分钟惰性清理；
- Cookie 安全属性：`HttpOnly`（JS 不可读）、`SameSite=Lax`（跨站 POST 不带 Cookie，缓解 CSRF）、HTTPS 时加 `Secure`（由 `HttpsRequest` Extension 判断）；
- 旧式 `X-Admin-Password` / `X-Upload-Password` 头兼容 API 调用；
- **部署模式**（`SHIGUANG_DEPLOY_MODE`）：
  - `public`（默认）：启动时强制 `SHIGUANG_ADMIN_PASSWORD` ≥ 8 位，否则拒绝启动；后台 / 上传 / 扫描受口令保护；上传 / 写接口按 IP 限流；
  - `intranet`：后台、上传、触发扫描全部免口令，限流上限归零；`/api/admin/session` 返回 `open: true`，前端后台隐藏登录 / 退出；**但** `is_admin_request` 只认显式凭据，避免匿名请求绕过「不再显示这张」；
- 路径安全：上传相对路径规范化（拒绝绝对路径 / `..` / 隐藏目录 / data 目录）、静态资源目录穿越防护、备份归档 `safe_archive_path`；
- CORS 仅同源默认关闭；配置 `SHIGUANG_CORS_ALLOW_ORIGIN` 后启用 `allow_credentials` + 显式请求头白名单，前端以 `VITE_API_BASE` 构建时使用 `credentials: 'include'`（仍推荐同域反向代理）；
- TLS：`rcgen` 自签 + `axum-server` rustls + `quinn` QUIC；HTTP/3 通过 HTTPS 响应的 `Alt-Svc: h3=":port"` 升级；
- 反向代理：`SHIGUANG_TRUST_PROXY` 白名单内的对端才采信 `X-Forwarded-For` / `X-Forwarded-Proto`（`src/http/client_ip.rs`），用于真实 IP 限流、Secure Cookie、HSTS；
- 请求链路追踪：`request_context` 中间件为每个请求生成/透传 `X-Request-Id`，并用 `timing::scope_request` 注入任务局部上下文；所有 `pub async fn`（api handler / service / repository）在函数入口有一个 `timing::Step` 守卫，Drop 时按 `request_id` 记录 `step` 与 `elapsed_ms`；步骤 ≥ `SHIGUANG_SLOW_STEP_MS`（默认 100ms）或请求 ≥ `SHIGUANG_SLOW_REQUEST_MS`（默认 500ms）时以 `warn` 写入默认日志。

**自测**：

- Cookie 会话和 `X-Admin-Password` 两种认证方式分别适合什么调用方？
- 内网模式为什么还要保留 `has_explicit_credentials`？
- HTTPS 端口上 `Alt-Svc` 是怎么让浏览器从 HTTP/2 升级到 HTTP/3 的？
- 线上发现 `GET /api/home` 变慢，怎样在不改代码的情况下看出慢在 handler、service 还是某个 SQL 步骤？

### 第 8 站：测试、构建与发布

- **后端单测**：写在对应模块 `#[cfg(test)] mod tests`（如 `stream.rs`、`config.rs`、`auth.rs`、`timing.rs`、`upload/tests.rs`、`proxy/tests.rs`、`auto_tag/tests.rs`、`post/tests.rs`、`backup/{archive,restore}.rs`）；当前共 87 单测。
- **后端集成测试**：`tests/api/*.rs`（当前 29 项），用 `router::build_router(state)` + `tower::ServiceExt::oneshot` 直接打路由（不起 TCP），`tests/api/common.rs` 提供 `test_config`（基于 `Config::for_test`；**新增 Config 字段时还要同步 `tests/api/common.rs`、`src/service/backup/restore.rs`、`src/service/proxy/tests.rs`、`src/service/upload/tests.rs` 里的结构体字面量**）、`setup`、`request`、`send_json`、`wait_scan`、`wait_proxy_ready`。按功能分文件：admin / uploads / media / hidden / posts / data / interactions / auto_tag / proxies。
- **前端单测**：Vitest（`*.test.ts`）：纯逻辑优先测（上传传输规则、sha256、布局计算、weather、api client）。
- **构建**：`npm run build` = `tsc --noEmit` + Vite；Vite 插件给 `dist/sw.js` 写入产物指纹，`rolldownOptions.output.codeSplitting` 拆 react / motion / icons / vendor；Rust release 用 `rust-embed` 把整个 `web/dist` 编进 exe，`[profile.release]` 开启 `lto = "thin"` / `codegen-units = 1` / `strip`（首次约 4 分钟）。
- **发布**：`cargo build --release` → 复制 `target/release/shiguang.exe` 到根目录（运行中占用时用 `CARGO_TARGET_DIR=target2`，不要杀用户进程）；仓库已初始化 git，主分支 `main` 包含基线 + 全部提交，改动前看 `git log` / `PROGRESS.md`。

**练习**：在 `tests/api/admin.rs` 新增一个测试，验证 public 模式口令错误返回 401 信封 `{code:40101}`；在 `web/src` 给 `format.ts` 加一个纯函数并写 Vitest。

---

## 3. 必学知识点清单（按优先级）

### 基础（不熟会卡住）

1. **Rust 所有权 / 借用 / `Arc` / `Clone`**：为什么到处都是 `Arc<Config>`、`Arc<Self>`；`tokio::spawn` 需要 `'static` 所以克隆 `Arc`。
2. **错误处理**：`anyhow::Result`（启动 / 内部）vs `thiserror` 枚举（`AppError`、`RangeError`）；`?` 与 `From` 转换。
3. **异步基础**：`async/await`、`tokio::spawn`、`tokio::select!`、`Mutex`（std 同步锁不跨 await）vs `tokio::sync::Mutex` / `Semaphore`。
4. **axum 0.8**：`Router`、`nest`、`route_layer`、`State`、`Path`、`Query`、`Json`、`Multipart`、`Extension`、`IntoResponse`、`middleware::from_fn_with_state`、`DefaultBodyLimit`。
5. **SQLx + SQLite**：`SqlitePool`、`query_as`、`FromRow`、`sqlx::migrate!`、事务、WAL、`PRAGMA`。
6. **HTTP 核心**：方法 / 状态码 / Header / Content-Type / `Range` / `Content-Range` / `206` / `304` / `ETag` / `Cache-Control` / multipart 表单 / Cookie 属性。
7. **React 19 + TS**：组件 / props / hooks（useState/useEffect/useMemo/useCallback/useRef）/ Context / 路由 / lazy+Suspense / 事件与原生 Pointer Events。
8. **CSS**：盒模型、Flex/Grid、定位（sticky/absolute/fixed）、层叠与权重、`!important`、CSS 变量、媒体查询、`backdrop-filter`、`env(safe-area-inset-*)`、`:has()`。

### 进阶（决定你能不能改得优雅）

- **SQL 与分页**：游标分页 vs offset；SQL 里做隐藏过滤保证 `limit+1` 准确；FTS5 trigram 与 LIKE 回退。
- **流式与大文件**：`ReaderStream` 流式响应、multipart 分块读取、分片上传 / 断点续传 / 原子 rename（`.part` → 正式文件，同盘 rename 原子）。
- **媒体基础**：EXIF（拍摄时间 / 方向 / GPS）、缩略图策略、转码（H.264 / AAC / faststart / `-progress` 解析）、dHash 感知哈希、Live Photo（iOS 资源配对 / Android Motion Photo XMP）、HEIC/HEIF 兼容。
- **浏览器能力**：`fetch` + AbortController、WebCrypto（上传预哈希 `sha256.ts`）、虚拟滚动、Pointer Events、Fullscreen / PiP、Service Worker / Cache API、PWA manifest。
- **网络与安全**：TLS/证书 SAN、HTTP/2 多路复用、QUIC/HTTP/3 与 `Alt-Svc`、CSP / X-Frame-Options / Permissions-Policy、CSRF（SameSite）、恒定时间比较、口令暴力破解锁定、限流算法（固定窗口 / 内存清理）、路径穿越、CORS。
- **工程化**：`tracing` 结构化日志与 `X-Request-Id`、`rust-embed`、Vite 插件、构建指纹缓存失效、集成测试 `oneshot`、`cargo clippy -D warnings`、单实例文件锁。

---

## 4. 关键文件地图（按「想改什么」找）

| 想改什么 | 先看这里 |
| --- | --- |
| 环境变量 / 部署模式 / 口令校验 | `src/core/config.rs`、`.env.example` |
| 启动顺序 / 后台任务 / HTTPS 启动 | `src/bootstrap.rs`（`run()` 步骤编排）、`src/main.rs`（二进制入口） |
| 路由表 / 统一响应 / 错误码 | `src/http/router.rs`、`src/api/mod.rs`、`src/api/response.rs`、`src/core/error.rs` |
| 模块分组 | `src/bootstrap.rs`（启动编排）、`src/core/`（config / error / state）、`src/http/`（router / http3 / tls / client_ip）、`src/utils/`（stream / timing）；`lib.rs` 做了旧路径 re-export |
| 服务装配（新增 Service 从这里接） | `src/core/state.rs` |
| 媒体列表 / 详情 / 缩略图 / 原文件 / Range | `src/api/media.rs`、`src/service/media.rs`、`src/repository/media/`、`src/utils/stream.rs` |
| 上传（流式 / 分片 / 秒传 / 配额） | `src/api/upload.rs`、`src/service/upload/` |
| 扫描 / 监听 / 跳过规则 | `src/service/scanner/`、`src/service/watcher.rs` |
| 缩略图 / 代理 / 活图 | `src/service/thumbnail.rs`、`src/service/proxy/`、`src/service/live/`、`src/client/ffmpeg.rs` |
| 认证 / 会话 / 限流 | `src/service/auth.rs`、`src/service/rate_limit.rs`、`src/api/admin/mod.rs`、`src/api/upload.rs` |
| 后台各页面接口 | `src/api/admin/{tags,auto_tag,collections,posts,data}.rs` |
| 数据库结构 / 查询 | `migrations/`、`src/repository/` |
| 备份 / 恢复 | `src/service/backup/{mod,archive,restore}.rs` |
| TLS / HTTP3 | `src/http/tls.rs`、`src/http/http3.rs` |
| 首页时间轴 | `web/src/pages/Timeline.tsx`、`pages/timeline/`、`components/HomeSections.tsx`、`hooks/useInfiniteMedia.ts` |
| 详情页 / 手势 / 视频播放器 | `web/src/pages/MediaDetail.tsx`、`pages/mediaDetail/`、`components/video/` |
| 上传页 | `web/src/pages/UploadPage.tsx`、`pages/upload/` |
| 后台页面 | `web/src/pages/Admin.tsx`、`pages/admin/` |
| 主题 / 显示设置 | `web/src/theme.tsx`、`components/DisplaySettings.tsx`、`styles/orbit.css`（第 1 节变量） |
| API 封装 / 类型 | `web/src/api/client.ts`、`api/*.ts`、`api/types/` |
| PWA | `web/public/sw.js`、`web/public/manifest.webmanifest`、`web/vite.config.ts` |

---

## 5. 动手练习（由浅入深）

1. **改文案 / 样式**：给 `Timeline` 的 Hero 加一句副标题，理解 `tsc` + Vite 构建循环（`SHIGUANG_WEB_MODE=static`）。
2. **加只读接口**：新增 `GET /api/stats/basic` 返回照片数 / 视频数（走 api → service → repository），并在首页页脚显示。
3. **加环境变量**：给 `Config` 加 `SHIGUANG_MAX_SCAN_DEPTH`，控制扫描目录深度（注意同步 4 处测试 `Config` 字面量）。
4. **加前端功能**：首页加「只看视频」筛选（前端过滤或新增查询参数，思考分页一致性）。
5. **写集成测试**：为「隐藏后不可直接访问 /thumb」「内网模式免密」补测试。
6. **进阶**：为 public 模式增加「访客访问口令」（保护整个浏览端）——需要设计会话角色 `Viewer`、中间件、登录页与前端 401 处理；这是练习全栈分层与安全设计的最佳题目。
7. **进阶**：给后台数据页加「磁盘 / 数据库体积趋势」只读视图，练习 service 聚合查询 + 前端表格。

---

## 6. 常见陷阱（踩过一次就记住）

- **CSS 权重 / 加载顺序**：`orbit.css` 最后加载；新增浅色覆盖时先查是否已有规则命中 `.topbar` 这类宽选择器（详情页顶栏的 bug 就是这么来的）。
- **测试 Config 字面量**：`Config` 每加一个字段，要同步改 `tests/api/common.rs`、`src/service/backup/restore.rs`、`src/service/proxy/tests.rs`（2 处）、`src/service/upload/tests.rs`。
- **公开枚举 / 结构体字段**：`DeployMode` 等放进 `src/core/config.rs` 后记得在 `tests/api/common.rs` 的 re-export 里补。
- **迁移不可修改**：线上库已经跑过 0001~0012，只能加 0013。
- **Windows 路径**：跳过规则用规范路径比较；本地测试故意放 `web/` 启动会触发自动回退上级目录逻辑。
- **exe 被占用**：运行中的 `shiguang.exe` 锁文件，发布构建用 `CARGO_TARGET_DIR=target2`，不要直接杀用户进程。
- **内网模式的隐藏过滤**：`is_authenticated(Admin)` 在 intranet 恒为 true，不能拿来做隐藏媒体的后台预览判断，必须用 `has_explicit_credentials`。
- **public 模式启动失败**：检查 `.env` 的 `SHIGUANG_ADMIN_PASSWORD` 是否 ≥ 8 位；家里局域网不需要口令就设 `SHIGUANG_DEPLOY_MODE=intranet`。

---

## 7. 自测题（能答上来就算过关）

1. 一次 `GET /api/media/1` 从路由到 SQL 经过哪几层？分别在哪个文件？
2. 为什么媒体列表用游标而不是 `OFFSET`？
3. 扫描一个 1 万文件的目录时，怎么避免重复入库？断点续跑体现在哪？
4. 上传一个大视频到最终可播放，中间生成了哪些文件？谁负责清理失败残留？
5. 浏览器播放视频拖到 50% 时，请求头和响应状态码分别是什么？
6. 为什么认证比较要写 `constant_time_eq`？登录失败锁定为什么要按 IP 隔离？
7. 浅色模式下详情页顶栏原本为什么会变成白色玻璃条？怎么修才不误伤首页顶栏？
8. `SHIGUANG_DEPLOY_MODE=intranet` 和 `public` 在 `AuthService` 里分别改变哪几个方法的返回值？
9. PWA 发版后用户怎么拿到新版本？`__SW_VERSION__` 起什么作用？
10. 如果要支持经 Nginx 反向代理的对外部署，现有哪两处实现会出问题？（提示：IP 来源、HTTP→HTTPS）

---

## 8. 全面审阅清单：还可以完善什么

> 按「先安全、再可靠、再体验、再工程、最后产品」排序。工作量：S≈半天内，M≈1~3 天，L≈一周以上。每条都给了可定位的文件，适合当阅读后的实战题目。部署层面的操作细节见 `DEPLOYMENT.md`。
>
> **2026-12-21 第三批已落地**：优化 / 界面 / 修复轮——#8 CORS 补齐（`allow_credentials` + 显式请求头 + 前端 `VITE_API_BASE` 时 `credentials: include`）、#10 CSP `connect-src` 收敛到同源 + 三个实际外部服务、#14 备份清单 `schema_version` 校验（恢复拒绝更新版本备份）、#16 Windows 控制台关闭 / 注销 / 关机触发优雅退出（托盘 / 服务仍未做）、#19 运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint（后台体积展示未做）、#28 `If-Range`、#29 视频缩略图优先第 1 秒（失败回退第 0 帧）、#30 `FfmpegClient` 全局并发预算（CPU 核数 1~4）、#31 前端上传超时 / 停滞看门狗 + 重试失败项（服务端单片大小校验未做）、#33 `useDialogFocus` 弹层焦点管理、#35 图片 `decoding=async`（比例占位未做）、#37 路由级 `ErrorBoundary`、#39 大图显示代理（现已提升为 3840px 照片 / 最高 4K 视频代理；更小响应式档位未做）、#42 前端拆 chunk + br/gzip + 静态资源 ETag/304、#46 `Config::for_test`（部分测试仍用结构体字面量）；另新增 git 仓库、`src/utils/timing.rs` 请求链路耗时追踪、发布 thin LTO。表中对应条目注明「已落地 / 部分落地」，剩余未做项保留作练习。
>
> **2026-12-19 第二批已落地**：#2 `SHIGUANG_BIND`（public 默认 127.0.0.1）、#3/#4 `SHIGUANG_TRUST_PROXY` + `src/http/client_ip.rs`（可信代理头、Secure Cookie、真实 IP）、#5 写接口 `Origin`/`Sec-Fetch-Site` 同源校验（`AppError::Forbidden` 40301）、#1 可选访客口令 `SHIGUANG_VIEWER_PASSWORD`（`Role::Viewer` + `/api/viewer/*` + 前端 `ViewerGate`）、#10 HTTPS HSTS、#15 日志保留 `SHIGUANG_LOG_KEEP_DAYS`、#16 SIGTERM 优雅退出 + WAL checkpoint、#23 图片解码宽高/内存上限 + 解码并发限制、#24 透明图白底合成、#46 `Config::for_test`、Docker 多阶段构建/Compose/Caddy 叠加层（`Dockerfile`、`docker-compose*.yml`、`deploy/`）。以下清单保留其余未做项与原始建议供继续练习。

### 8.1 P0 · 对外部署（public）必须优先考虑的项

| # | 问题 | 位置 / 现状 | 建议 | 量 |
| --- | --- | --- | --- | --- |
| 1 | **（已落地：可选开启）浏览端完全开放**：时间轴、详情、原图 / 视频下载、评论、隐藏对任何能访问端口的人开放，只有后台 / 上传 / 扫描受保护 | `src/api/mod.rs` 浏览者路由、`src/api/media.rs` | 增加访客口令（新角色 `Viewer`，中间件拦截 `/api/*` 浏览者接口与静态页；登录页 + 前端 401 处理），或明确依赖反向代理层鉴权 | L |
| 2 | **（已落地）明文 HTTP 0.0.0.0:8787 与口令 / Cookie 明文传输** | `src/core/config.rs::bind_addr`、`src/bootstrap.rs` | 新增 `SHIGUANG_BIND`（public 默认只绑 `127.0.0.1`），并给 public 模式启动日志加显著警告；可提供「public 模式必须显式开启 HTTP」选项 | S |
| 3 | **（已落地）反向代理下 Secure Cookie 缺失**：`HttpsRequest` 只在直连 HTTPS 路由注入 | `src/http/router.rs:20-22,101-118`、`src/api/admin/mod.rs::login` | 加 `SHIGUANG_TRUST_PROXY`（可信代理 IP 列表），当请求来自可信代理且 `X-Forwarded-Proto: https` 时视为 HTTPS | S |
| 4 | **（已落地）反向代理下真实 IP 丢失**：限流 / 登录锁定取 `ConnectInfo`，代理后全是代理 IP | `src/api/mod.rs::write_rate_limit`、`src/service/auth.rs::login_from`、`src/api/upload.rs` | 同上：仅当对端是可信代理时解析 `X-Forwarded-For` 最右可信地址，统一封装 `client_ip(req)` | S |
| 5 | **（已落地）跨站请求伪造（CSRF）面**：内网免密模式下，恶意网页可用简单表单 POST 打 `/api/upload`（multipart）或 `/api/family/picks/{id}`（无体 POST），不需要预检 | `src/api/mod.rs` 写路由、`src/api/upload.rs`、`src/api/interactions.rs` | 对所有非 GET/HEAD 的 `/api/*` 校验 `Origin` / `Sec-Fetch-Site`（或要求自定义头 `X-Requested-With`），同源或可信代理来源才放行；双提交 token 也可以 | S |
| 6 | **DNS Rebinding / Host 头未校验**：内网免密时，攻击者域名解析到局域网 IP 后浏览器会当作同源 | `src/http/router.rs` | 校验 `Host` 只允许配置的主机名 / IP 列表（可先用宽松默认），或内网模式仅依赖 LAN 隔离但文档明确提示（注：写接口同源校验已落地，缩小了影响面） | M |
| 7 | **EXIF 隐私与原图下载**：详情 / 原图 / 下载会暴露拍摄位置 GPS 与完整元数据 | `src/service/metadata.rs`、`src/api/media.rs`、详情信息面板 | public 模式可配置隐藏 GPS 字段 / 默认关闭原图下载，或提供后台按媒体批量清除元数据的导出 | M |
| 8 | **（已落地）CORS 跨域模式半成品**：`CorsLayer` 未开 `allow_credentials(true)`，前端 `credentials: 'same-origin'`，跨域部署下 Cookie 会话不生效 | `src/http/router.rs:76-96`、`web/src/api/client.ts:107` | 要么补齐（`allow_credentials` + 前端 `include` + 明确 Origin 白名单），要么移除该环境变量避免误用 | S |
| 9 | **登录与会话加固**：会话只在内存（重启全掉线，已文档化）；无「退出所有设备」；口令强度只校验长度；错误锁定内存可被重启重置 | `src/service/auth.rs` | 增加会话持久化可选开关 / 口令强度提示；后台加「注销全部会话」；锁定按用户名 / 全局滑动窗口；HTTPS 强制时才算真正安全 | M |
| 10 | **（已落地：HSTS + connect-src 收敛；style-src 仍 unsafe-inline）CSP / 安全响应头可再收紧**：CSP `connect-src` 放开 `http: https: ws: wss:`，`style-src 'unsafe-inline'`；HTTPS 无 HSTS；`/api/health` 暴露版本与管理开关状态 | `src/http/router.rs:151-180`、`src/api/mod.rs:128-146` | HTTPS 路由加 `Strict-Transport-Security`；`connect-src` 收敛到 `'self'` + 天气域名（若开启）；health 可只返回最小字段或按模式裁剪 | S |
| 11 | **天气定位外发**：TV 天气会把浏览器定位发给 `api.open-meteo.com` | `web/src/hooks/useCurrentWeather.ts`、`weatherProvider.ts` | 已有开关（默认自动定位），可补首次使用提示 / 默认手动城市；文档注明隐私影响 | S |

### 8.2 P1 · 数据可靠性与运维

| # | 问题 | 位置 / 现状 | 建议 | 量 |
| --- | --- | --- | --- | --- |
| 12 | **原图不在 `.sgbackup`**：只含 DB / data 根文件 / tls / trash | `src/service/backup/archive.rs::collect_sources` | 提供 `tools/backup-media.ps1` 模板（robocopy / rsync + 校验清单 + 定时任务）并链接到文档（已在 `DEPLOYMENT.md` 给出示例） | S |
| 13 | **备份归档明文**：内含数据库、TLS 私钥、回收站文件 | `src/service/backup/archive.rs` | 可选：导出后加密 / 提示用户离线保存；或只备份 DB 不含 `tls/`（重新生成证书代价不大） | M |
| 14 | **（已落地）跨版本恢复无版本校验**：旧程序可能恢复新版本数据库；恢复只在下次启动校验 `quick_check`，不检查迁移版本上限 | `src/service/backup/restore.rs` | 在 manifest 记录 schema 迁移最大版本；恢复前拒绝「备份版本 > 当前程序支持」并明确提示 | S |
| 15 | **（已落地）日志无保留策略**：按天滚动但不删除旧文件 | `src/bootstrap.rs::cleanup_old_logs` | 增加 `SHIGUANG_LOG_KEEP_DAYS` 启动时清理旧日志；或文档加定期清理计划任务 | S |
| 16 | **（部分落地：已支持 Windows 控制台关闭 / 注销 / 关机；托盘 / 服务未做）优雅退出覆盖不全**：只监听 `Ctrl+C`；任务管理器 / 服务停止不会执行收尾 | `src/bootstrap.rs::shutdown_signal` | Windows 控制台关闭事件 / 服务控制信号处理；将后台任务 abort → 等待收尾 → `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`；`optimize` 后补一次 WAL 截断 | M |
| 17 | **孤儿缓存文件**：删除媒体时会清理缩略图，但代理 / live / 缩略图在被外部删文件、异常中断、旧版本遗留时可能残留 | `data/thumbs`、`data/proxies`、`data/live` | 后台「数据」页加「清理孤儿缓存」巡检任务（对比 DB 媒体 id 与磁盘文件），定期或手动触发 | M |
| 18 | **目录写满 / 权限错误处理**：扫描、缩略图、SQLite 写入磁盘满时表现未统一 | `thumbnail.rs`、`scanner/scan.rs`、`repository/db.rs` | 统一提示「磁盘空间不足」并把失败写入后台健康概览；启动前检查 data 写权限已有，可加剩余空间阈值告警 | M |
| 19 | **（部分落地：运行期每 12h optimize + PASSIVE checkpoint；后台体积 / integrity_check 展示未做）数据库维护**：仅启动 `quick_check` + 退出 `optimize`；无定期 `PRAGMA integrity_check`、无统计/体积展示 | `src/repository/db.rs`、后台数据页 | 后台显示 DB / WAL 体积、最后备份时间、最近扫描错误；可手动触发 checkpoint / integrity_check | S |
| 20 | **文件移动非原子**：跨盘时 `copy + remove`，中途崩溃可能出现两边都有 | `src/service/trash.rs::move_file` | 崩溃恢复时按命名规则去重；或移动前写 journal / 移动后校验大小哈希 | S |
| 21 | **Windows 服务 / 托盘缺失**：只有登录计划任务脚本 | `tools/install-autostart.ps1` | 可加 NSSM / Windows Service 方案说明或托盘程序；关机自动停止时的数据安全见 #16 | L |
| 22 | **health 信息量有限**：无磁盘剩余、最近扫描错误、版本以外的运行指标 | `src/api/mod.rs::health`、`src/service/trash.rs::health` | 管理端 `/api/admin/health` 已有部分；可给公网 `/api/health` 精简字段、给监控加 `/metrics` 或管理端 JSON | S |

### 8.3 P2 · 媒体处理与播放

| # | 问题 | 位置 / 现状 | 建议 | 量 |
| --- | --- | --- | --- | --- |
| 23 | **（已落地）图片解码未显式限制尺寸**：`image` crate 默认 `max_alloc=512MB`，超大像素图会先占大块内存再缩略，并发时可能吃光内存 | `src/service/thumbnail.rs:167-190`、`resize_file_to_jpeg` | 用 `ImageReader::limits(Limits { max_image_width: Some(…), max_image_height: Some(…), max_alloc: Some(…) })`；同时限制同时解码的并发数（信号量） | S |
| 24 | **（已落地）透明 PNG / WebP 转 JPEG 变黑**：`img.to_rgb8()` 直接丢 alpha | `src/service/thumbnail.rs::encode_jpeg_atomic` | 先合成到白 / 主题色底再编码（`DynamicImage::to_rgb8` 前用 `imageops::overlay` 或 `RgbaImage` 混合） | S |
| 25 | **EXIF 时间按服务器本地时区解释**：拍摄地跨时区照片时间会偏；无时区信息 | `src/service/metadata.rs:153-155` | 文档说明；可考虑“只按墙上时间”或按文件 / 设备时区配置；导出展示时标注来源 | S |
| 26 | **视频兼容边界**：HDR / 10-bit HEVC / 高码率、竖屏 Edge 黑屏待复测；代理固定规格 v3 | `src/service/proxy/mod.rs`、`src/service/video.rs` | 按设备能力提供多档代理（低码率 / HDR 映射）；视频代理排队可显示总进度；旧版本代理清理策略 | M |
| 27 | **视频首播等待转码**：按需生成，无预生成策略 | `src/service/proxy/`、`scanner` | 可在扫描后后台低优先级预生成热门 / 最近上传视频代理，或按访问频率预热 | M |
| 28 | **（部分落地：已支持 If-Range；end<start 仍按 RFC 忽略 Range 返回 200）Range 细节**：多段 Range 直接回 200（RFC 允许忽略）；`bytes=50-10` 这类 end<start 返回 200 而非 416 | `src/utils/stream.rs:17-18,56-58` | 若要严格 RFC：end<start 返回 416；多段可维持忽略；补 `If-Range` / 条件请求用例 | S |
| 29 | **（已落地：视频先取第 1 秒再回退第 0 帧）缩略图黑帧 / 动图**：视频取第 0 秒可能是黑帧；GIF 只取首帧；Live Photo 视频帧未特殊处理 | `src/service/thumbnail.rs`、`ffmpeg.rs` | 视频缩略图取 1 秒或可读帧（`thumbnail` filter）；GIF 保留首帧即可但可加标识 | S |
| 30 | **（已落地：FfmpegClient 全局预算 1~4；图片解码另有 4 路信号量）并发资源无全局上限**：缩略图 / 代理 / 扫描各自并发控制，缺少统一 CPU/内存预算 | `proxy`（并发 2）、`scanner`、`thumbnail` | 统一 `Semaphore` 或按 CPU 核数配置并发；低配机器可设环境变量调低 | M |
| 31 | **（部分落地：前端超时 / 看门狗 / 重试失败项已做；服务端单片大小校验未做）上传细节**：分片大小未校验「单片 ≤ CHUNK_SIZE」（body 上限是 2×CHUNK_SIZE）；异常中断留下的 `upload-sessions/*.json` 清理依赖 24h 逻辑，可加过期清理 | `src/api/upload.rs`、`src/service/upload/chunk.rs`、`mod.rs::cleanup_stale_partials` | 校验单片大小、补会话过期清理与测试；上传页显示剩余配额 | S |
| 32 | **缺失文件巡检**：按内容哈希重定位依赖扫描触发；主盘离线时缺失去重需人工确认 | `src/service/scanner/pairing.rs`、后台数据页 | 缺失文件列表加「一键重定位」已有手动上传；可加按文件名 / 尺寸启发式提示 | M |

### 8.4 P3 · 前端体验、性能与可访问性

| # | 问题 | 位置 / 现状 | 建议 | 量 |
| --- | --- | --- | --- | --- |
| 33 | **（已落地：useDialogFocus 覆盖 Sheet / SearchOverlay / ArchivePanel）弹层无焦点管理**：`Sheet` / `ArchivePanel` / `SearchOverlay` 没有 focus trap、焦点归还、`aria-modal` 不完整（ArchivePanel / SearchOverlay 无 `aria-modal`）；`ActionSheet` 类似 | `web/src/components/ui/Sheet.tsx`、`pages/timeline/ArchivePanel.tsx`、`components/SearchOverlay.tsx`、`ui/ActionSheet.tsx` | 统一弹层 hook：打开时记录 activeElement → 聚焦第一个可交互元素 → Tab 循环 → 关闭还原；补 `aria-modal` / `aria-labelledby` | M |
| 34 | **详情页键盘可达性**：沉浸模式只能触摸轻点切换；Esc 只关侧栏；视频快捷键只有焦点在播放器内才生效，与全局 ←/→ 切图行为需说明 | `MediaDetail.tsx:146-169`、`useVideoPlayer.ts:381-418`、`usePhotoGestures.ts` | 加键盘快捷键（如 `I` 切换沉浸、`F` 全屏、`Esc` 退出沉浸 / 返回上一级），并在 UI 帮助 / 无障碍标签中说明；播放器快捷键用 `preventDefault` 已阻止冒泡没问题 | S |
| 35 | **（部分落地：decoding=async 已加；固定比例占位未做）图片解码 / 布局稳定**：网格缩略图已有 lazy loading，但缺少 `decoding="async"` / 固定宽高比占位（`MediaCard` 可能已有比例）；详情大图切换无骨架尺寸导致抖动 | `components/MediaCard.tsx`、`pages/MediaDetail.tsx`、`ViewImage.tsx` | 用后端返回的 width/height 生成占位比例；大图解码 `decoding="async"`；预加载已有 neighbors 预取可扩展到视频 poster | S |
| 36 | **离线体验弱**：PWA 只缓存静态外壳，离线时 API 全失败，页面可能显示网络错误而非友好离线页 | `web/public/sw.js`、`api/client.ts` | 检测 `navigator.onLine` 显示离线提示条；SW 对导航离线回退带提示版本；记录上次首页 JSON 作为只读离线缓存（隐私可选项） | M |
| 37 | **（部分落地：路由级 ErrorBoundary 已加；unhandledrejection 提示未做）错误边界覆盖有限**：`ErrorBoundary` 只捕获渲染错误，事件 / 异步错误会静默；无路由级边界 | `web/src/components/ErrorBoundary.tsx`、`App.tsx` | 路由级 `<ErrorBoundary>`；`unhandledrejection` 提示 toast；可选上报本地日志（不上传） | S |
| 38 | **移动端交互边界**：iOS Safari 100dvh / 安全区已处理；但下拉刷新、长按菜单、视频全屏横屏、手势与滚动冲突需要真机回归 | `Timeline.tsx`、`MediaDetail.tsx`、`usePhotoGestures.ts` | 真机测试清单；Android 返回手势与详情切换配合；`overscroll-behavior` 防误触 | M |
| 39 | **（部分落地：>3840px 照片走 3840px 显示代理、视频最高 4K 代理；更小响应式档位 / srcset 未做）大图 / 长视频性能**：详情直接加载原图 / 代理，超大原图（如 100MP）移动端解码慢；无响应式缩略图档位 | `ViewImage.tsx`、`api/media.ts` | 增加中等尺寸视图（如 1600px）用于详情页，原图仅下载；`srcset` 可选 | M |
| 40 | **大字模式覆盖不全**：`data-text-size=large` 只覆盖部分选择器 | `styles/orbit.css:3414,3444` | 审计所有固定 `px` 字号（媒体详情、后台表头、TV）；改用相对字号或补充覆盖 | M |
| 41 | **视觉细节**：浅色 / 深色对比度、毛玻璃在低端设备性能（`backdrop-filter` 面积大）、后台表格在窄屏的横向滚动 | `styles/orbit.css`、`pages/admin/*` | Lighthouse / 对比度检查；低端机可检测 `prefers-reduced-transparency`；后台窄屏验证 | S |
| 42 | **（已落地：拆 react/motion/icons/vendor + br/gzip + 静态 ETag/304，主 chunk 约 96KB）前端包体**：主 chunk 508KB（gzip 162KB）有 Vite 警告 | `web/vite.config.ts`、`package.json` | 拆 `motion` / `lucide-react` 按需、`manualChunks`；检查首屏是否引入后台大组件（已 lazy） | S |

### 8.5 P4 · 工程质量、测试与文档

| # | 问题 | 位置 / 现状 | 建议 | 量 |
| --- | --- | --- | --- | --- |
| 43 | **没有 E2E 自动化**：之前 CDP 验证是一次性脚本 | `tests/` 仅 Rust；`web/src/**/*.test.ts` 仅单测 | Playwright 冒烟：首页加载 / 登录后台 / 上传 / 详情手势 / TV / 主题切换；可加 `npm run e2e` + 临时数据目录脚本 | M |
| 44 | **没有 CI 配置**：只有本地 `tools/check.ps1` | 根目录 | GitHub Actions / Gitea Actions 跑 fmt + clippy + test + npm test + build；缓存 cargo/npm | S |
| 45 | **Rust 测试面可再补**：HTTP3 / TLS 握手、上传并发、备份跨版本、Range 边界、配置解析（`from_env`）缺集成测试 | `tests/api/` | 用 `tempfile` + 环境变量串行化测试 `Config::from_env` 的 public 缺口令 / intranet 限流归零；HTTP3 可做单测协议适配 | M |
| 46 | **（部分落地：已有 Config::for_test，仍有测试用结构体字面量）配置结构体字面量分散**：新增 `Config` 字段要同步改 5 处测试字面量（已发生） | `tests/api/common.rs`、`src/service/backup/restore.rs`、`proxy/tests.rs`、`upload/tests.rs` | 提供 `Config::for_test(root)` 工厂或 `Default` + 结构更新语法，只改一处 | S |
| 47 | **前后端类型靠手写对齐**：`api/types/*.ts` 与 Rust `models/` 手动同步 | `web/src/api/types/`、`src/models/` | 可生成 JSON Schema / `ts-rs` 导出类型（注意依赖只走 USTC / npmmirror 约束，可用本地构建脚本） | M |
| 48 | **前端无 Lint / Format 工具**：只靠 `tsc --noEmit` | `web/package.json` | 加 ESLint（react-hooks 规则）+ Prettier；或接入 Biome（注意依赖镜像） | S |
| 49 | **旧式参数残留**：`adminApi.*(password)` 已基本传空字符串，仍保留参数 | `web/src/api/admin.ts` | 清理 `_password` 参数与调用点，接口更清晰 | S |
| 50 | **无性能基准**：10 万媒体列表、扫描、缩略图压力未知（用户明确排除过基准，但值得记录） | — | 生成合成媒体目录跑扫描与分页耗时；记录基线到 PROGRESS | M |
| 51 | **发布可复现 / 杀软误报**：无版本号注入 UI（仅有 health version），Windows 未签名 exe 可能被 Defender 拦 | `Cargo.toml` 版本 0.1.0 | 在后台 / 关于页显示版本与构建时间；可选代码签名；release 构建脚本化 | S |

### 8.6 P5 · 产品功能路线（按家庭相册场景）

- **访问与分享**：访客口令 / 家庭多用户账号、带过期时间的分享链接（单张 / 合集 / 帖子）、禁止下载开关、评论审核 / 作者删除 / 编辑、家庭身份昵称持久化。
- **整理与发现**：手动相册编排（拖拽排序、封面）、地图视图（GPS 点聚合）、人物 / 场景识别、更多相似维度（连拍 / 模糊检测）、视频片段裁剪与封面选择、批量导出 / 打包下载 zip、打印 / 幻灯片模式。
- **采集与同步**：手机相册自动备份（背景上传、断点续传跨刷新持久化、PWA Share Target 接收分享）、iOS 快捷指令 / 桌面同步脚本、RAW 格式预览、导入去重提示已有相似。
- **家庭互动**：Web Push 新照片 / 新评论提醒、片单成员与排序、动态时间线筛选、一起看同步播放进度（当前一起看是否同步播放？可进一步做房间 / 控制端 / 弹幕）。
- **大屏与设备**：Chromecast / DLNA / AirPlay、Apple TV 体验、TV 端天气与时钟设置持久化、遥控器优化说明。
- **运维与部署**：Windows 托盘 + 服务、Docker 镜像与 compose、一键升级脚本（备份 → 替换 exe → 重启 → 校验）、日志保留、指标导出。

> **建议的动手顺序**：上方已落地项可当作案例阅读（如 #8 CORS、#14 备份版本、#29 缩略图取帧、#30 全局预算、#42 拆包）；继续动手优先挑仍未完成的 S 级项，如 #18 磁盘满 / 权限错误统一处理、#31 服务端单片大小校验、#35 宽高比例占位、#48 前端 Lint / Format、#51 版本号展示；再按兴趣挑 P5 产品功能与 `PROGRESS.md`「下一步建议」里的观测项（watcher 增量扫描、CSS 收敛、SWR 缓存等）。每做一项都补一个集成测试或 Vitest，并在对应改动之后更新 `PROGRESS.md` / 相关文档（`README.md`、`docs/CONFIGURATION.md`、`DEPLOYMENT.md`）。

---

## 9. 关键数据流时序（读代码时对照）

### 9.1 浏览请求（`GET /api/media/{id}`）

```
浏览器 apiGet('/api/media/42')
  → 自动带 X-Viewer-Id（localStorage 随机 id）
  → router.rs: TraceLayer → CompressionLayer → request_context(X-Request-Id + timing::scope_request + 请求耗时日志) → security_headers → api::router
  → api/media.rs::detail（Path/State/HeaderMap）
      viewer = viewer_from_headers
      admin  = is_admin_request（只认显式管理员凭据）
      MediaService::get_for_viewer(42, viewer, admin)
        → MediaRepository::get(42)（SQLite）
        → 若 !admin 且 hidden_repo.is_hidden(viewer, 42) → 404
      posts = PostService::refs_for_media(42)
      live = MediaService::live_companion(row)
  → ApiResponse::ok(MediaDetail) → JSON {code:0,message:"ok",data:{...}}
```

### 9.2 目录扫描（启动 / 监听 / 手动触发 → 入库）

```
bootstrap.rs: scanner.try_start()（或 watcher 防抖 600ms / POST /api/scan）
  → ScannerService::try_start 加锁置 running=true → tokio::spawn(run_scan)（内层再 spawn 隔离 panic）
  → collect_media_files 遍历 media_dir（walkdir + 跳过规则）
  → list_all_for_scan 一次载入 path → MediaRow 索引（逐文件不再查库）
  → 逐文件：路径规范 → 对比 mtime/size → 新文件取上传共享哈希（KnownHashes）或计算 SHA-256 / dHash、
    EXIF / ffprobe 元数据（FfmpegClient 全局并发预算）、缩略图（视频优先第 1 秒）、Live Photo 配对、入库 media 表
  → 结束后 mark_dirty 自动合集、pending 则补扫；状态写回 ScanStatus 供前端轮询
```

### 9.3 上传（小文件直传 / 大文件分片）

```
小文件：UploadPage → useUploadQueue（并发 2 个 worker；安全上下文且 ≤24MB 才用 WebCrypto 预哈希，其余直接上传）
  → POST /api/upload (multipart；XHR 带 30s 无进度停滞看门狗，自动重试最多 3 次)
  → require_upload（限流 + 口令 / 内网免密）
  → 逐字段 field.chunk() 流式写 .part + 累计 SHA-256 + 前 64 字节魔数校验
  → 大小 / 哈希 / 魔数 / 配置检查 → 重复内容复用 → QuotaReservation → finalize 原子 rename 到 media_dir
  → 触发扫描（入库后前端轮询 / 刷新看到新照片；扫描直接复用上传时算好的 SHA-256 / KnownHashes）

大文件（>4MB 走分片，见 web/src/pages/upload/transfer.ts 与 useUploadQueue.ts）：
  chunk/init（指纹 + 大小 + 哈希）→ 命中旧会话返回 offset 断点续传
  → 分片 4MB 先 arrayBuffer() 读入内存包成 Blob 再 XHR append（120s 无进度停滞看门狗；偏移必须连续，服务端支持幂等重传，偏移冲突返回 409；超时 / 网络错误会重新 init 对齐偏移续传，最多重试 4 次）；上传队列挂在路由之上，切页不中止，上传期间申请 Screen Wake Lock 防锁屏暂停
  → chunk/{id}/complete（前端 5 分钟超时）：校验大小 / 魔数 / SHA-256 / 重复 / 配额 → finalize → 删除会话
  → 任一项最终失败会标红并继续其余文件；完成页可「重试失败项」（保留已成功项，分片从服务端偏移续传）
  → iPhone 相册多选视频时，系统先导出 / 转码 / 下载 iCloud 原片，`input.files` 延迟到达（前端轮询 + 180s 兜底与等待提示）
```

### 9.4 代理生成与视频播放（HEIC / HEVC → 浏览器可播）

```
GET /api/media/42/view
  → 不需要代理（≤3840 浏览器兼容照片 / 可直接播放视频）→ 原文件流
  → 需要代理：HEIC/HEIF、最长边 >3840 的照片（GIF 除外）、超过 3840×2160 或非兼容视频 → 未就绪返回 202 + view_state
  → POST /api/media/42/prepare（幂等、失败冷却）
      ProxyService：信号量限并发（2）→ data/proxies/{id%256}/{id}.v4.jpg（照片）或 {id}.v4.mp4（视频）
      照片：HEIC 走 ffmpeg decode_photo_to_jpeg + 缩放；普通大图走 image crate（EXIF 方向转正 + 缩到 3840）
      视频：ffmpeg v4 规格（H.264 High / level 自适应 / 30fps / ≤3840×2160 / AAC / faststart）
  → 前端 useViewUrl 轮询直到 ready → 播放器请求 /view（Range / If-Range）
  → GET /api/media/42/view 带 Range: bytes=... → stream.rs 解析 → 206 + Content-Range + ReaderStream
  → 原文件始终可通过 /api/media/42/file 下载（不受显示代理影响）
```

### 9.5 隐藏与恢复（设备维度）

```
浏览者长按 / 右键 → HideProvider → POST /api/hide {media_id, reason} + X-Viewer-Id
  → 写入 hidden 表（viewer_id, media_id, reason）
  → 后续该设备所有列表 / 详情 / 缩略图 / 原文件请求在 SQL / service 层被过滤（404）
  → 后台「被隐藏」按原因分组展示 → 恢复（删记录）或移入回收站（全设备不可见）
```

### 9.6 备份与恢复

```
后台创建备份 POST /api/admin/backups
  → VACUUM INTO 得到一致 DB 快照 → collect_sources（DB / data 根文件 / tls / trash）
  → spawn_blocking 写 .sgbackup：MAGIC + 清单(路径/大小/SHA-256/schema_version) + 文件字节，写时二次哈希校验 → 原子 rename

恢复 POST /api/admin/backups/{name}/restore
  → 解包校验路径安全 / 总大小上限 / schema_version 不高于当前程序 → 暂存到 data/restore-pending/
  → 下次启动 apply_pending_restore：quick_check + 迁移版本校验 → 备份当前 DB 到 pre-restore-* → 替换 DB → 复制其余文件 → 清理
```

### 9.7 登录会话

```
POST /api/admin/login {password}
  → AuthService::login_from：按 (角色, IP) 检查锁定 → constant_time_eq 比较
  → 成功签发随机 token（内存 HashMap，12h）→ Set-Cookie sg_admin_session=...; HttpOnly; SameSite=Lax; [Secure]
  → 后续请求 cookie_value 取 token → token_valid 校验角色与过期
  → 退出：logout 删除 token + 清 Cookie；重启会清空所有内存会话
```

---

## 10. 数据库速查（对照 `migrations/`）

| 表（迁移） | 作用 | 读代码时注意 |
| --- | --- | --- |
| `media`（0001 起，0002~0012 多次加列） | 媒体主表：路径、类型、拍摄时间、本地月日/年、宽高、大小、mtime、哈希、dHash、EXIF/GPS、`proxy_path`、`live_companion_of`、`live_video_path`、`deleted_at`、`trash_path`、`missing_at` | 隐藏过滤、回收站软删、Live Photo 伴生行、大图/HEIC/视频代理都靠这里字段；`visible_media_condition` 是查询前提 |
| `tag` / `media_tag` / `media_auto_tag` | 标签定义、媒体-标签关联、自动打标记录 | 浏览者端接口不暴露「标签」概念，只暴露由标签聚合出来的合集 |
| `collection_meta` | 每个合集（按标签维度聚合）的简介、封面等元数据 | 「合集」不是独立表，是标签聚合后的逻辑对象；元数据放这里 |
| `auto_collection` | 自动合集（同月同地点、事件簇）与固定 / 忽略标记 | 由 `AutoCollectionService` 标脏重建 |
| `post` / `post_media` | 帖子（草稿 / 发布 / 精选、封面、本地月日）与媒体关联顺序 | 草稿对浏览者 404；精选 3 天后重新浮出规则见测试 |
| `hidden_media` | 设备维度隐藏（viewer_id, media_id, reason） | 后台按原因分组；与软删独立；SQL 过滤用 `NOT IN (SELECT media_id FROM hidden_media WHERE viewer_id = ?)` |
| `family_comment` / `family_reaction` / `family_pick` | 评论、表情回应（按设备）、家庭片单 | 帖子与媒体的互动都存这里；移除媒体时由 0012 触发器清理孤儿 |
| `post_fts` / `tag_fts` / `collection_meta_fts` | FTS5 trigram 全文索引（帖子标题/正文、标签值、合集元数据） | `service/search.rs` 走 FTS，<3 字符回退 LIKE |
| `_sqlx_migrations` | sqlx 迁移版本记录 | 启动时 `migrate!` 自动执行未应用迁移；迁移前会做备份；备份清单的 `schema_version` 取自这里 |

> 回收站不是独立表：软删 = `media.deleted_at` 置时间 + `trash_path` 记录文件在 `data/trash/` 的相对路径；超期由 janitor 清理。
> 显示代理 / 大图显示代理统一存放在 `data/proxies/{id%256}/{id}.v4.jpg|.v4.mp4`，路径记在 `media.proxy_path`。

**查询约定**：

- 所有浏览者查询必须带 `visible_media_condition`（不要写漏 `deleted_at IS NULL` / `live_companion_of IS NULL`）；
- 隐藏过滤要放进 SQL（`NOT IN (SELECT media_id FROM hidden_media WHERE viewer_id = ?)`）而不是取回后再过滤，否则分页 `limit+1` 会不准；
- 新增迁移文件按 `0013_xxx.sql` 顺序命名，旧文件不可改；迁移版本号同时会被写入备份清单 `schema_version`，用于拒绝旧程序恢复新库；
- 列表排序键统一 `(taken_at, id)` 双字段，游标 `taken_at_id` 编码解码在 `service/media.rs`。

---

## 11. 调试手册（按场景查）

| 场景 | 做法 |
| --- | --- |
| 后端某个接口返回不对 | `RUST_LOG=shiguang=debug` 看请求日志；用 `curl -i` 直接请求，带 `-H 'X-Viewer-Id: dev'` 模拟设备；对照 `src/api/response.rs` 信封 |
| **某个 API / 某个步骤慢** | 默认日志里搜 `event=http.request.slow` / `event=step.slow`（target `shiguang::timing`，字段 `request_id / http_method / http_route / http_target / http_status / duration_ms / duration_us / threshold_ms` 或 `step / duration_ms / duration_us / request_id`）；要看完整链路把 `RUST_LOG=shiguang::timing=debug`，按 `request_id` 串起 `api::*`（handler）→ `service::*` → `repository::*` 每一层耗时，分片上传可看 `event=upload.chunk.appended` 的 `receive_ms`（网络）与 `process_ms`（落盘）；阈值由 `SHIGUANG_SLOW_STEP_MS`（默认 100）与 `SHIGUANG_SLOW_REQUEST_MS`（默认 500）控制，0 = 关闭告警 |
| **上传进度不动 / 某几个文件失败** | 前端 XHR 120s 无进度停滞看门狗会自动中断重试，分片上传重新 init 对齐服务端偏移续传（最多 4 次；409 偏移冲突同样重新 init），最终失败标红并继续其余文件；分片发送前先 `arrayBuffer()` 读入内存再包内存 Blob（绕开 iOS Safari 对 `File.slice()` XHR 请求体不触发响应 onload 的 bug）；上传队列挂在路由之上，切页不会中止上传且上传期间申请 Screen Wake Lock；看服务端日志有无 `收到上传文件` / `分片上传完成`；完成页点「重试失败项」 |
| iPhone 相册选完多个视频要等一会 | iOS 系统层先导出 / 转码 HEVC、下载 iCloud 原片，`input.files` 延迟到达；页面显示等待提示（最长 180s），不是上传接口慢 |
| TV 大图出现黑色网格 / 黑线 | 确认 >3840px 照片已走 3840px 显示代理（`needs_proxy` / `data/proxies`）；真机仍复现记录电视型号、浏览器内核与具体照片 |
| 前端 401 / 404 / 429 难查 | DevTools Network 看响应 `{code,message}`；401 看是 admin 还是 upload 角色；429 看是否限流窗口 / 口令锁定 |
| 想快速反复改前端 | `SHIGUANG_WEB_MODE=static` + `npm run build`，或 `npm run dev`（Vite 代理 `/api` 到 8787） |
| 数据库里某张照片不对 | 只读打开 `data/shiguang.db`，查 `media` 行；不要手改线上库，用后台接口或测试临时库复现 |
| 扫描没扫到 / 扫多了 | 看 `src/service/scanner/paths.rs` 的跳过规则；确认启动目录（在 `web/` 会自动回退上级）；看日志跳过原因 |
| 缩略图 / 代理失败 | 看日志 `ffmpeg` 路径与错误；检查 `tools/ffmpeg/ffmpeg.exe`；临时删对应 `data/proxies/...` 重试；`?force=1` 忽略冷却（HEIC / 视频 / >3840 大图都共用代理目录） |
| 主题 / 样式冲突 | DevTools → Elements → Styles 看规则来源与权重；`orbit.css` 倒数第二加载、`admin.css` 最后加载（仅后台）；用 `?theme=light|dark` 与 `?daypart=` 快速复现 |
| 测试失败 | `cargo test --test api admin:: - --nocapture` 跑单个集成测试；注意 `Config` 字段改动要同步测试字面量（含 `for_test`）；测试用临时媒体目录 |
| 想验证 HTTP3 / TLS | `curl --http3 https://127.0.0.1:8443/api/health -k`（需支持 h3 的 curl）；或浏览器 DevTools Protocol 看协议版本；自签证书用 `-k` / 信任 |
| 临时数据隔离 | 设置 `SHIGUANG_MEDIA_DIR` / `SHIGUANG_DATA_DIR` 指向 `%TEMP%` 副本；验证完停止进程并删除临时目录；不要动 `data/`、`uploads/` |

---

## 12. 四周学习计划（每天 1~2 小时）

| 周 | 目标 | 任务 |
| --- | --- | --- |
| 第 1 周 | 跑通 + 理解骨架 | 读 README / docs/CONFIGURATION / PROGRESS / DEPLOYMENT；跑起来；读 `main.rs`（入口）/ `bootstrap.rs`（`run()` 步骤编排）/ `core/config.rs` / `core/state.rs` / `http/router.rs` / `core/error.rs`；跟 `GET /api/health` 与 `/api/home` 两条请求；完成练习 1（改首页文案） |
| 第 2 周 | 后端核心 | 读 `api/media.rs` + `service/media.rs` + `repository/media/queries.rs`；读 `stream.rs` 并跑 `cargo test stream`；读 `scanner/` 与 `upload/` 主线；跟一次上传 / 分片；完成练习 2（加只读统计接口） |
| 第 3 周 | 前端与样式 | 读 `main.tsx` / `App.tsx` / `api/client.ts` / `hooks/` / `Timeline.tsx` / `MediaDetail.tsx`；读 `usePhotoGestures.ts` 与 `useVideoPlayer.ts`；用 DevTools 调试一次主题覆盖；完成练习 4（只看视频筛选） |
| 第 4 周 | 安全、部署与测试 | 读 `auth.rs` / `admin/mod.rs` / `upload.rs`（鉴权部分）/ `tls.rs` / `http3.rs`，对照 `DEPLOYMENT.md`；完成练习 5（补集成测试）；选一个第 8 节 S 级项动手改并写测试，更新 PROGRESS |

---

## 13. 术语表

| 术语 | 含义 |
| --- | --- |
| 拾光 / Orbit | 项目名 / 视觉体系名（深空影院 dark + 晨光画廊 light 双主题） |
| 浏览者 / 整理者 | 普通看照片的人（无登录）/ 后台上传整理的人（admin） |
| 隐藏（Hide） | 「不再显示这张」：按设备 `X-Viewer-Id` 生效，不删原文件，后台可恢复 |
| 回收站（Trash） | 软删除：`deleted_at` 标记 + 原文件移到 `data/trash/`，默认保留 30 天 |
| 代理（Proxy） | HEIC / HEVC / 非浏览器兼容视频 / 最长边 >3840 大图的浏览器显示派生版本（3840px JPEG / 最高 4K H.264 MP4），原文件不变 |
| 秒传 / 预检查哈希 | 上传前在浏览器算 SHA-256 调 `/api/upload/check` 命中已有内容则免传；仅在安全上下文（HTTPS/localhost）且 ≤24MB 时启用 WebCrypto |
| 耗时追踪（timing） | `src/utils/timing.rs` + `shiguang::timing` 日志目标：结构化事件 `http.request.completed / http.request.slow / step.completed / step.slow`，字段 `duration_ms / duration_us / threshold_ms`，按 `request_id` 关联 |
| Live Photo / 伴生视频 | iOS 实况照片的配对视频行或 Android Motion Photo 提取出的视频 |
| 缩略图 / dHash | 480px JPEG 缩略图 / 感知哈希，后者用于相似照片分组（汉明距离 ≤ 6） |
| 自动合集 | 按标签 / 时间地点自动生成的合集（`auto_collections`），可固定或忽略 |
| 系统辅助隐藏 | `live_companion_of`：伴生视频不单独出现在时间轴 / 合集 |
| 统一信封 | 所有 JSON 响应 `{code, message, data}`；二进制接口除外 |
| 部署模式 | `SHIGUANG_DEPLOY_MODE=public|intranet`（见 `DEPLOYMENT.md`） |
| 实例锁 | `data/locked` 文件独占锁，防止两个进程同时写同一数据目录 |

---

## 14. 延伸学习关键词（按需搜索）

- **Rust / 后端**：the book《The Rust Programming Language》、rustlings、`tokio` tutorial、axum 0.8 examples、`sqlx` SQLite guide、`thiserror` vs `anyhow`、`rust-embed`、`tower` Service / Layer、`http-body`、`tracing`。
- **数据库**：SQLite WAL mode、FTS5 trigram tokenizer、cursor pagination、SQLite `VACUUM INTO`、`PRAGMA quick_check / optimize / journal_mode`。
- **HTTP / 网络**：MDN HTTP Range requests、RFC 9110 Range、ETag / conditional requests、HTTP/2 & HTTP/3 入门、QUIC、`Alt-Svc`、Cookie `HttpOnly` / `SameSite` / `Secure`、CSP、CORS、CSRF、Open Web Application Security Project (OWASP) Cheat Sheets。
- **媒体**：EXIF 规范、ffmpeg filters（`thumbnail` / `scale`）、H.264 Baseline/Main/High、faststart、HEIC/HEIF / HEVC、Android Motion Photo、iOS Live Photo 配对。
- **前端**：react.dev 官方文档（Hooks、Suspense、Error Boundaries）、TypeScript handbook、Web Pointer Events、Fullscreen API、Picture-in-Picture、Service Worker / Cache API、PWA 指南、`@tanstack/react-virtual`、`motion` 文档、CSS 层叠权重与 `:has()`、`backdrop-filter`、`env(safe-area-inset-*)`。
- **测试与工程**：Vitest 文档、Playwright、`cargo clippy` lints、GitHub Actions Rust + Node 缓存、Vite 插件 API、Windows 计划任务 / 服务（NSSM）。

