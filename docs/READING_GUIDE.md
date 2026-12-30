# 拾光源码阅读路线图

> 面向「**熟悉 Rust、TS/React 较弱**、想把项目读懂再动手优化」的读者。
>
> 配套文档：[`ARCHITECTURE.md`](ARCHITECTURE.md)（架构总览）、[`ROADMAP.md`](ROADMAP.md)（技术债与计划）、[`../README.md`](../README.md)（项目概览）。
> 本文的定位不同：它是一份**按调用顺序走读的路线**，每条路线给出起点、终点、关键文件和「读的时候该盯什么」。

---

## 0. 先给结论：为什么你会觉得复杂

不是代码乱，而是三件事叠在一起：

1. **功能面广**：后端约 2.1 万行 Rust、前端约 1.7 万行 TS/TSX、样式约 2.6 万行 CSS，覆盖扫描、上传分片、转码代理、Live Photo、TV、备份恢复、HTTP/3、自动打标等十几个领域。
2. **少数巨型文件**：`web/src/styles/orbit.css`（约 8850 行）、`web/src/pages/Timeline.tsx`（677 行）等。
3. **注释偏「模块级」**：每个文件顶部的 `//!` 写得不错，但函数内部「为什么这么写」偏少。

**2026-12-26 / 12-28 已完成三轮**：
- 第一轮（第 7.1–7.3 节）：把最影响阅读的几个大文件按职责拆分，并补充「为什么」注释；
- 第二轮（第 7.4 节）：工程化与发布（全平台 Release、Windows / MSRV CI、Biome、依赖审计并升级 sqlx 0.9）、测试纵深（Vitest 组件 / Hook 测试、Playwright E2E、后端边界测试）、性能（事件级增量扫描、320/640/1280 响应式缩略图、10 万级基准与部分索引、按路由拆 CSS）；
- 第三轮（第 7.5 节）：100 万级基准与归档预聚合（`archive_counts` 490.8ms → 0.096ms）、Rocket 风格启动横幅（启动步骤日志降为 debug）。
每个阶段都跑通 `cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` / `cargo test`（当前 95 单测 + 37 集成）/ `npm run lint` / `npm test`（16 文件 70 项）/ `npm run e2e`（5 条）/ `npm run build`。

所以现在的阅读策略是：**顺着调用链读通 3 条主线，再按兴趣选读数据流**。不要一上来从头文件读到尾文件。

### 怎么用这份指南

- 四站可以独立阅读，不必一次读完；每站末尾有「读完你应该能回答」的自测问题。
- 引用格式 `src/api/mod.rs:98` 表示「文件第 98 行附近」，编辑器里可以直接跳转。
- 建议同时开两个终端：
  - `cargo doc --no-deps --open`：看 Rust 类型/函数签名比读源码快；
  - `cd web && npm run dev`：对照浏览器实际行为看前端代码。
- 标注「第一遍可跳过」的部分不影响理解主线。

| 站 | 内容 | 建议时间 | 适合谁先读 |
| --- | --- | --- | --- |
| 第一站 | 启动链路 | 30 分钟 | 所有人 |
| 第二站 | 一次请求的一生 | 45 分钟 | 所有人 |
| 第三站 | 核心数据流（5 选 1~2） | 60–90 分钟 / 条 | 有兴趣的领域 |
| 第四站 | 前端（TS 弱友好） | 90 分钟 | 想改界面 / 全栈 |

---

## 1. 全景地图

### 1.1 代码规模

| 目录 | 行数（约） | 职责 | 难度 |
| --- | --- | --- | --- |
| `src/bootstrap/` + `lib.rs` + `main.rs` | 1,490 | 启动 / 退出流程编排 + 启动横幅（拆分后见第 7 节） | ★★ |
| `src/core/` | 1,050 | 配置 `config`（按主题分组解析）、错误 `error`、装配中心 `state` | ★★ |
| `src/http/` | 1,150 | 路由 / 中间件 `router`、HTTPS / HTTP/3、可信代理 IP | ★★★ |
| `src/api/` | 2,900 | handler：解析参数 → 调 service → 统一响应 | ★ |
| `src/service/` | 11,100 | 业务逻辑（24 个模块，最大的一层） | ★★★ |
| `src/repository/` | 3,300 | SQL（唯一写 SQL 的地方） | ★★ |
| `src/models/` | 920 | serde 数据结构（API 出入参 / 领域对象） | ★ |
| `src/client/` | 380 | ffmpeg / ffprobe 子进程封装 | ★★ |
| `src/utils/` | 260 | HTTP Range 解析、请求链路耗时追踪 | ★ |
| `tests/api/` | 5,950 | 端到端集成测试（真实建库 + 扫临时目录 + 发 HTTP 请求） | ★ |
| `web/src/**/*.ts(x)` | 16,800 | React 19 + TS 前端 | ★★（TS 弱的话先看第四节） |
| `web/src/styles*/*.css` | 23,300 | 自研 CSS 设计系统（`orbit.css` 占约 8850 行，文件头有章节索引） | 读的时候靠搜索类名 |

### 1.2 依赖方向（读代码时永远先确认自己在哪一层）

```mermaid
flowchart TD
    A["src/main.rs<br/>进程入口"] --> B["bootstrap/mod.rs<br/>run() 编排 + 5 个子模块"]
    B --> C["core/config.rs<br/>环境变量 → Config"]
    B --> D["repository/db.rs<br/>连接池 + 迁移"]
    B --> E["core/state.rs<br/>Services::new 装配中心"]
    E --> F["http/router.rs<br/>全局中间件 + /api 挂载"]
    F --> G["api/mod.rs<br/>路由表 + 角色中间件"]
    G --> H["api/*<br/>handler"]
    H --> I["service/*<br/>业务"]
    I --> J["repository/*<br/>SQL"]
    I --> K["client/ffmpeg.rs<br/>外部进程"]
    J --> L[("SQLite WAL<br/>data/shiguang.db")]
    I --> M[("data/thumbs · proxies · trash · upload-sessions")]
    F --> N["web/dist 嵌入资源<br/>rust-embed"]
```

**三条铁律**（记在脑子里，读任何文件都能对号入座）：

1. `api` 不写 SQL；SQL 只出现在 `repository/`。
2. 所有浏览查询必须带 `visible_media_condition`（`deleted_at IS NULL AND live_companion_of IS NULL`），见 `src/repository/mod.rs`。
3. 原文件永远不改；派生文件只写到 `data/` 下的 `thumbs / proxies / live / trash / upload-sessions`。

---

## 2. 第一站：启动链路（约 30 分钟）

**目标**：理解「一个 exe 启动后，哪些东西被创建、谁依赖谁、服务怎么开始监听」。

按这个顺序读：

| 顺序 | 文件 | 看什么 |
| --- | --- | --- |
| 1 | `src/main.rs:6` | 只有一行 `shiguang::bootstrap::run().await`，入口极薄 |
| 2 | `src/bootstrap/mod.rs:29` `run()` | 13 个步骤的顺序编排；每个步骤函数在 5 个子模块里，名字即文档 |
| 3 | `src/bootstrap/logging.rs` | 日志初始化（控制台 + 按天滚动文件）、过期日志清理 |
| 4 | `src/bootstrap/lifecycle.rs` | 配置读取、数据目录锁、待恢复备份、数据库打开/检查/迁移、状态装配、HTTP 绑定 |
| 5 | `src/bootstrap/servers.rs` | HTTPS / HTTP3 / 备份调度 / 数据库周期维护；`serve()` 衔接退出信号（失败只告警不影响主服务） |
| 6 | `src/bootstrap/banner.rs` | 启动横幅：ASCII 标题 + 四组参数表（运行环境 / 网络与协议 / 存储与外部工具 / 后台任务与功能）；TTY 彩色 / 非 TTY 纯文本 / JSON 日志模式输出结构化「拾光已就绪」事件 |
| 7 | `src/bootstrap/shutdown.rs` | 退出信号（Unix / Windows 控制台关闭）、优雅退出、WAL 收尾 |
| 8 | `src/core/config.rs:115` `from_env()` | 编排 10 个分组解析函数（`resolve_cwd` / `resolve_media_dir` / `parse_passwords` / `parse_limits` / `parse_web_settings` / `parse_https_settings` …）；想查某个环境变量直接搜变量名 |
| 9 | `src/repository/db.rs` | SQLite 连接池参数（WAL、busy_timeout、pragma）、`migrate!` 宏 |
| 10 | `src/core/state.rs:72` `Services::new()` | **最值得先读的一个函数**：repo → 工具服务 → 业务服务的完整依赖图都在这 150 行里 |
| 11 | `src/http/router.rs:134` `build_router()` | `/api` 挂载、静态资源 fallback、三层中间件 |
| 12 | `src/api/mod.rs:98` `router()` | 路由分三组：`write_routes`（限流）/ `viewer_routes`（访客口令）/ `open_routes`（health、scan、admin、upload） |

**读的时候注意**：

- `bootstrap/lifecycle.rs` 里 `open_database` 的顺序不能换：quick_check → 迁移前快照 → 迁移。
- `Services::new` 里每个服务都包在 `Arc<...>` 里，是为了在 handler 之间共享同一个单例（包括内部的状态锁、信号量、并发预算）。看到 `Arc::clone` 不要慌，就是共享所有权。
- `bootstrap/shutdown.rs` 的 `shutdown_gracefully`：停 HTTP/3 → abort 后台任务 → 等待扫描/转码收尾 → `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`，这是 SQLite 长时间运行不膨胀的关键。
- `bootstrap/mod.rs` 的 `run()` 里 `_log_guard` 与 `_instance_lock` 必须活到进程结束（注释里写明了）。

**自测**：

- [ ] 能不能说出 `AppState` 里四个字段各自的作用？（`config` / `pool` / `services` / `web`）
- [ ] 单实例锁是怎么做的，文件在哪？（`src/bootstrap/lifecycle.rs` `acquire_instance_lock`，`data/locked`）
- [ ] 扫描器（`ScannerService`）和上传服务（`UploadService`）共享了什么？（`service/hash.rs` 的 `KnownHashes`，上传算过的哈希扫描直接复用）
- [ ] 工作目录停在 `web/` 启动时会发生什么？（`core/config.rs` `resolve_cwd` 自动退回上级目录）

---

## 3. 第二站：一次请求的一生（约 45 分钟）

**目标**：拿 `GET /api/media/42` 当样本，走完「中间件 → handler → service → repository → 响应/错误」全链路。

### 3.1 路径追踪

```
浏览器 fetch('/api/media/42', { headers: { 'X-Viewer-Id': ... } })
  │
  ▼ web/src/api/client.ts:75  apiRequest()
  │    自动带 X-Viewer-Id（viewer.ts），拆 {code,message,data} 信封，失败抛 ApiError
  ▼
src/http/router.rs:134  build_router
  │    security_headers（最外层）
  │    → [可选 CORS]
  │    → request_context（解析真实 IP、X-Request-Id、timing::scope_request、HSTS）
  │    → CompressionLayer（文本类压缩，二进制跳过）
  │    → TraceLayer
  │    → /api/* 进 api::router；其余进 static_handler（SPA fallback）
  ▼
src/api/mod.rs:98  router
  │    viewer_routes 上的 require_viewer（public 模式 + 配了访客口令才生效）
  │    写接口额外挂 write_rate_limit；最后统一挂 same_origin_guard
  ▼
src/api/media.rs:76  detail()
  │    Path(id) + State(AppState) + HeaderMap
  │    viewer = viewer_from_headers(&headers)
  │    admin  = is_admin_request(&state, &headers)
  ▼
src/service/media.rs:65  MediaService::get_for_viewer()
  │    repository 取行 → 非管理员且该设备隐藏了它 → NotFound
  ▼
src/repository/media/mod.rs  MediaRepository::get_by_id()
  │    sqlx::query_as::<_, MediaRow>(...)
  ▼
ApiResponse::ok(detail) → Json → { code: 0, message: "ok", data: {...} }
```

### 3.2 四个必须认识的公共件

| 件 | 位置 | 作用 |
| --- | --- | --- |
| `ApiResponse<T>` / `ApiResult<T>` | `src/api/response.rs` | 统一成功信封 `{code:0,message:"ok",data}` |
| `AppError` | `src/core/error.rs` | 业务错误 → HTTP 状态码 + 五位业务码 + `{code,message,data:null}`；内部错误只打日志不外泄 |
| `Step` 耗时守卫 | `crates/sg-timing/src/lib.rs`（`src/utils/timing.rs` re-export） | 函数入口 `let _timing_step = Step::new("api::xxx");`，Drop 时输出耗时（target `sg_timing`）；超过阈值的记为 warn |
| `scope_request` | `crates/sg-timing/src/lib.rs` | 中间件里用 `tokio::task_local!` 把 `request_id` 和慢阈值注入整个请求链路 |
| `ClientInfo` | `src/http/client_ip.rs:134` | 支持可信反向代理的真实客户端 IP / HTTPS 判定，写入请求 extensions，限流和日志用 |
| `ApiError` | `web/src/api/client.ts` | 前端对应的错误类型，带 `status` 和 `code` |

### 3.3 前端如何消费（对照着看）

- `web/src/api/media.ts` 等文件把 `apiGet/apiPost` 包成 `mediaApi.detail(id)` 这样的方法。
- 返回类型定义在 `web/src/api/types/`：具体类型由 ts-rs 从 Rust 模型生成到 `generated/`（`cargo test` 自动重新生成，CI 校验漂移），业务域文件只做 re-export；`Dimension` / `HideReason` 等纯前端字面量联合保留手写。
- 列表接口用游标分页：`(taken_at, id)` 双字段，`limit + 1` 判断是否还有下一页；相关 SQL 见 `src/repository/media/queries.rs:72` `list_stream`，条件枚举见 `src/repository/mod.rs` 的 `StreamFilter`。

**小练习（10 分钟，不改逻辑）**：

1. 在 `src/api/mod.rs` 的 `health` 里找一个字段，追到它来自哪个 service 的哪个方法。
2. 读 `src/api/media.rs:320` `serve_file()`：找出它处理了哪四种 HTTP 语义（304 / 200 / 206 / 416），以及 `If-Range` 不匹配时为什么退回 200。
3. 读 `src/api/media.rs:207` `view()`：为什么有的媒体返回 202，前端 `web/src/hooks/useViewUrl.ts:24` 收到后要轮询？

---

## 4. 第三站：核心数据流（按兴趣选读）

每条数据流都是「入口 → 服务 → 仓库 → 落盘/落库」的结构，挑 1~2 条读透即可，其余用到再回来看。

### 4.1 扫描入库

```
全量：bootstrap / 上传完成 / POST /api/scan / watcher 溢出（need_rescan）
  → ScannerService::try_start()            src/service/scanner/mod.rs（加锁置 running，spawn 隔离 panic）
  → collect_media_files()                  src/service/scanner/paths.rs:133（遍历 + 跳过规则）
  → list_all_for_scan()                    一次载入 path → MediaRow 索引，逐文件不再查库
  → 逐文件：路径规范化 → 对比 mtime/size → 哈希/EXIF/ffprobe/缩略图 → Live Photo 配对 → 入库
  → 结束后 pair_live_photos + mark_missing_files 全量巡检

增量（文件监听）：watcher.rs 防抖 600ms 合并路径 → ensure_scan_soon_paths(paths)
  → try_start_incremental() → run_scan_incremental(paths)（scanner/scan.rs）
  → 只处理这些路径：find_by_path 单点查询 + process_file
  → 路径不存在（删除 / 改名旧路径）：mark_removed_path 标缺失、解除 Live 配对
  → 扫描进行中到来的路径并入 pending_paths，结束后自动补跑；全量请求优先
```

- 关键文件：`scanner/mod.rs`（状态机 + 全量/增量补跑）、`scanner/scan.rs`（`run_scan` 全量、`run_scan_incremental` 增量、`process_file` 单文件入库）、`scanner/paths.rs`（跳过规则 + 扩展名分类）、`scanner/pairing.rs`（iOS 配对视频识别）、`watcher.rs`（`relevant_paths` 筛选事件路径）。
- 读的时候盯：**幂等**（同一文件靠 路径 + mtime + size + 哈希 去重）、**后台预算**（ffmpeg 并发信号量在 `client/ffmpeg.rs`）、**KnownHashes**（扫描和上传共享哈希，避免重复算 SHA-256）、**改名**（新路径可能按内容哈希自动重新定位，沿用原 id）。
- 第一遍可跳过：`pairing.rs` 的字节级解析、`auto_tag` 的触发细节。

### 4.2 看一张图 / 播一个视频（缩略图、显示代理、Range 流）

```
缩略图：GET /api/media/{id}/thumb[?w=320|640|1280]  src/api/media.rs → ThumbnailService（默认 480；档位懒生成）
显示：  GET /api/media/{id}/view         src/api/media.rs:207
          ├─ 不需要代理 → serve_file 原文件
          └─ 需要代理（HEIC、>3840px 照片、不兼容视频）→ 未就绪返回 202
               POST /api/media/{id}/prepare   → ProxyService::ensure_started()  src/service/proxy/mod.rs:241
               前端 useViewUrl 轮询 → ready → 再请求 /view
下载：  GET /api/media/{id}/file          src/api/media.rs:187 → serve_file
```

- 关键文件：`src/service/thumbnail.rs`、`src/service/proxy/mod.rs`（并发去重 + 失败冷却 + 版本号 `PROXY_SCHEME_VERSION`）、`src/service/proxy/cache.rs`（按容量 LRU 清理）、`src/utils/stream.rs:12`（`parse_range`，4 个单测）、`src/api/media.rs:320`（`serve_file` 的 ETag/Range/ReaderStream）。
- 读的时候盯：**原文件不改**、**版本号让旧缓存失效**、**Range 单段解析与 `ReaderStream` 流式发送**（不把大文件读进内存）。
- 前端配套：`web/src/hooks/useViewUrl.ts`、`web/src/components/ViewImage.tsx`。

### 4.3 上传（小文件直传 + 大文件分片续传）

后端（`src/api/upload/` 目录，拆成 3 个子模块）：

| 步骤 | 入口 | 关键文件 |
| --- | --- | --- |
| 路由表 | `src/api/upload/mod.rs:31` `router()` | 拆 `public`（登录/退出/会话）与 `protected`（挂 `require_upload`）两组；`normalize_hash` 共享 |
| 鉴权 / 会话 | `src/api/upload/session.rs`：`require_upload:24`、`session_status:47`、`login:67`、`logout:89` | 单 IP 限流 + 上传口令（Cookie 或 `X-Upload-Password`） |
| 小文件直传 | `src/api/upload/direct.rs:65` `upload()`；秒传预检查 `check_duplicate:34` | 流式写 `.part` + 累计 SHA-256 + 魔数校验（不整块读内存）；6 步处理顺序写在函数文档注释里 |
| 分片 | `src/api/upload/chunk.rs`：`chunk_init:33` / `chunk_append:64` / `chunk_complete:105` / `chunk_cancel:122` | `src/service/upload/chunk.rs`（会话持久化、偏移校验、幂等重传、409 冲突） |
| 配额 / 限流 / 磁盘空间 | — | `src/service/upload/mod.rs`（`QuotaReservation` 是 Drop 守卫）、`src/service/upload/pending.rs`（秒传哈希） |
| 路径安全 | — | `src/service/upload/paths.rs`（防路径穿越、魔数白名单） |

前端：

```
web/src/pages/upload/UploadQueueContext.tsx   队列挂在路由之上（App.tsx 中包在 ViewerGate 外层）
  → useUploadQueue.ts:58                      并发 2 个 worker；≤24MB 且安全上下文才用 WebCrypto 预哈希
  → transfer.ts                               分片阈值 4MB、构建上传项、进度模型
  → api/upload.ts                             XHR 封装 + 30s/120s 无进度看门狗 + 重试
```

- 读的时候盯：**超时看门狗**、**偏移必须连续**（重传幂等、冲突 409 后重新 init 对齐）、**为什么队列 Provider 必须在 ViewerGate 外层**（切页/口令检查卸载 Provider 会触发取消分片会话，`App.tsx` 有注释）。
- 第一遍可跳过：iOS Safari 的特殊处理注释（先知道有这回事即可）。

### 4.4 自动整理与发现

| 能力 | 入口 | 关键文件 |
| --- | --- | --- |
| 自动打标（GPS 地点 + 同天同地点事件） | `AutoTagService::try_start` `src/service/auto_tag/mod.rs:119` | `cluster.rs`（网格近似 + 并查集）、`places.rs`（places.json 读写）、`job.rs`（执行与断点续跑） |
| 相似照片 | `SimilarService` | `src/service/similar.rs`（dHash + 汉明距离） |
| 全文搜索 | `SearchService` | `src/service/search.rs`（FTS5 trigram，<3 字符回退 LIKE） |
| 自动合集 | `AutoCollectionService` | `src/service/auto_collection.rs`、`src/repository/auto_collection.rs` |
| 首页聚合「今天 / 那年今日 / 新入库」 | `HomeService` | `src/service/home.rs`、`src/api/home.rs` |

- 这一组的特点是「算法 + 业务状态机」混合，注释相对多（每个文件顶部有说明）。先读 `similar.rs`（最短）→ `search.rs` → `auto_tag/mod.rs`（子模块分工在文件头）。

### 4.5 安全与运维

| 主题 | 入口 | 关键文件 |
| --- | --- | --- |
| 角色与口令（public / intranet） | `AuthService` | `src/service/auth.rs`（admin / upload / viewer 三种角色，Cookie 或请求头） |
| 可信反向代理 IP | `resolve_client_info` `src/http/client_ip.rs:134` | 同源写保护 `is_same_origin_write:209`，防 CSRF |
| 限流 | `WriteRateLimiter` | `src/service/rate_limit.rs`（固定窗口 + 过期清理） |
| HTTPS / HTTP/2 / HTTP/3 | `bootstrap/servers.rs` `start_https` | `src/http/tls.rs`（rcgen 自签）、`src/http/http3.rs`（quinn + h3，把 axum Router 用 oneshot 适配） |
| 备份 / 恢复 | `/api/admin/backups*` → `src/api/admin/data/backups.rs` | `src/service/backup/{archive,restore,mod}.rs`、`data/backups`、`.sgbackup`；恢复为「暂存 + 下次启动替换」 |
| 回收站 / 缺失 / 健康 | `/api/admin/trash*`、`/api/admin/missing*`、`/api/admin/health` → `src/api/admin/data/{hidden_trash,media_health}.rs` | `src/service/trash/`（`recycle.rs` 回收站生命周期、`missing.rs` 缺失记录、`health.rs` 健康概览）、`src/repository/hidden.rs` |
| 隐藏 | `HiddenService` | `src/service/hidden.rs`、`src/repository/hidden.rs` |

- HTTP/3 那块（`http3.rs`）是纯协议适配，第一遍只要知道它存在、失败不影响主服务即可。
- 备份恢复注意「待恢复备份在下一次启动、打开数据库之前替换」（`bootstrap/lifecycle.rs` `apply_pending_backup`）。
- 后台数据页接口 `src/api/admin/data/` 按路由组拆成 `hidden_trash.rs`（隐藏/回收站）、`backups.rs`、`media_health.rs`（健康/重复/相似/缺失重定位），`mod.rs` 统一再导出，路由表不变。

---

## 5. 第四站：前端（TS/React 弱优先读）

### 5.1 先建立心智对照：Rust ↔ TS/React

| Rust（你熟的） | TS / React（先这样类比） | 容易踩的点 |
| --- | --- | --- |
| `struct` + `serde` | `interface` / `type`（`web/src/api/types/*.ts`） | 运行时没有反序列化校验，字段缺了就是 `undefined` |
| `Result<T, E>` | `Promise<T>`，失败 reject `ApiError` | 用 `try/catch` 接；未 catch 会变成 unhandled rejection |
| `enum` + `match` | 字面量联合类型 `'pending' \| 'done'` + `switch` / 条件表达式 | TS 会做穷尽检查（`noFallthroughCasesInSwitch` 已开） |
| `impl` 方法 | 模块导出的普通函数 / `xxxApi = { list, detail }` 对象 | 没有 `self`，数据靠参数传 |
| `trait` | `interface`（结构化类型，鸭子类型） | 不需要 `impl` 声明，形状一致就兼容 |
| `Arc<Service>` 单例 | React Context（`UploadQueueProvider`、`HideProvider`、`ToastProvider`） | Context 变了会让整棵子树重渲染 |
| `&mut` 修改字段 | `setState(newValue)`，**不能原地改** | 依赖数组（`useEffect(..., [deps])`）漏了会读到旧值；`useRef` 才是可变格子且不触发渲染 |
| 生命周期 | 组件挂载/卸载 = `useEffect` 执行/清理函数 | 清理函数里取消请求（`AbortController` / `cancelled` 标志），否则卸载后 setState |
| `async fn` | `async function` + `await` | `forEach` 里 `await` 不会等；用 `for...of` 或 `Promise.all` |
| `Option<T>` | `T \| null \| undefined` | 两者都要判：`x == null` 同时覆盖 `null` 和 `undefined` |
| 自定义 Hook（`useXxx`） | 可以类比「带状态的函数对象」：内部用 `useState/useRef`，返回 `{ 值, 回调 }` | 必须在组件顶层/Custom Hook 顶层调用，不能放在 `if` / 循环里；调用顺序每次渲染必须一致 |

编译检查：`web/tsconfig.json` 已开 `strict`、`noUnusedLocals`、`noUnusedParameters`；`npm run build` 会先跑 `tsc --noEmit`。没有 ESLint，代码风格靠人工 + 少量 `vitest` 单测。

### 5.2 启动与路由

```
web/src/main.tsx     createRoot → <StrictMode><ThemeProvider><ToastProvider>
                       <MotionConfig><ErrorBoundary><App/>
web/src/App.tsx      <BrowserRouter>
                       <UploadQueueProvider>      ← 上传队列必须活在路由之上
                         <ViewerGate>             ← 访客口令门（session 检查，401 时弹口令框）
                           /tv  → TvPage（懒加载）
                           *    → MainShell：HideProvider → RouteBoundary → Suspense → Routes
                                  + MobileTabBar
```

- `React.lazy` 把 MediaDetail / Admin / Tv / Upload / Family 拆成独立 chunk（首屏只加载 Timeline）。
- `RouteBoundary` 用 `key={location.pathname}` 做到「某一页崩了，切到别页就恢复」。

### 5.3 API 层

- `web/src/api/client.ts:75` `apiRequest()`：拼 `API_BASE`、带 `X-Viewer-Id`、超时（默认 15s）、`AbortSignal`、拆统一信封、失败抛 `ApiError`。
- `web/src/viewer.ts`：`getViewerId()` 在 localStorage 生成/读取一个随机 id，后端用它做「按设备隐藏」。
- `web/src/api/{media,home,collections,discover,feed,posts,interactions,admin,upload,viewer}.ts`：每个后端资源一个薄封装，对应 `src/api/` 下的模块。

### 5.4 通用 hooks（按需读）

| Hook | 作用 | 对应后端 |
| --- | --- | --- |
| `useInfiniteFeed`（`hooks/useInfiniteFeed.ts`） | 时间轴混合流（媒体 + 帖子）游标分页 | `/api/feed`、`StreamFilter` |
| `useInfiniteMedia`（`hooks/useInfiniteMedia.ts:28`） | 单类型媒体流分页 | `/api/media` |
| `useHome`（`hooks/useHome.ts`） | 首页聚合 + 8s 轮询 | `/api/home` |
| `useViewUrl`（`hooks/useViewUrl.ts:24`） | 处理显示代理 202 状态并轮询 `/prepare` | `ProxyService` |
| `useScrollRestoration` | 返回时间轴时恢复滚动位置 | — |
| `useMediaQuery` | 响应式断点 | — |

### 5.5 三个重点页面

**① `pages/Timeline.tsx`（677 行，编排者）**

读法：不要从头读到尾，先看 `Timeline.tsx:78` 的 state 清单，把它当「一个组件里的 4 组关注点」；其余逻辑已拆到 `pages/timeline/`：

- 网格偏好：`timeline/preferences.ts`（localStorage 键名、选项表、`read*/save*` 容错读写）；
- 流数据：`useInfiniteFeed('desc', anchor, anchorTs)`、`useHome()`、虚拟滚动（`@tanstack/react-virtual`）、`buildRows / layoutFor` 等**纯布局函数在 `pages/timeline/layout.ts`**（有单测 `layout.test.ts`）；
- 选择模式：`timeline/useMediaSelection.ts`（`selectedIds` / `selecting` + 批量加片单 / 下载 / 隐藏 + 撤销 toast）；
- 下拉刷新：`timeline/usePullToRefresh.ts`（触摸手势 + 冷却）；
- 弹层：`timeline/ArchivePanel.tsx`（年月跳转）、`timeline/DensityPopover.tsx`（桌面网格布局弹层）、`timeline/MobileToolsSheet.tsx`（手机端「更多」抽屉）、`components/SearchOverlay.tsx`（⌘K 搜索）、`components/DisplaySettings.tsx`（外观设置）。

**② `MediaDetail` + 播放器**

- `pages/MediaDetail.tsx`（507 行）：详情数据拉取 + 沉浸式布局；手势在 `pages/mediaDetail/usePhotoGestures.ts`（缩放/滑动）；小组件在 `pages/mediaDetail/parts.tsx`。
- 视频播放器分两层 + 5 个子 Hook：
  - `components/VideoPlayer.tsx:11`：懒加载壳；
  - `components/video/useVideoPlayer.ts:27`：**对外门面**，返回结构不变（`VideoPlayerImpl` 的契约），内部组合：
    1. `useUiVisibility.ts`（控制层自动隐藏 / 唤醒计时，53 行）
    2. `usePlaybackControls.ts`（播放 / 暂停、音量、静音、倍速、seek，173 行）
    3. `useProgressBar.ts`（进度条拖拽与悬停时间预览，93 行）
    4. `useFullscreenPip.ts`（全屏与画中画，66 行）
    5. `usePlayerGestures.ts`（单击 / 双击 / 键盘快捷键，209 行）
  - `components/video/VideoPlayerImpl.tsx:7`：纯视图 + 事件绑定；常量与工具在 `components/video/types.ts`。
- 先在浏览器里点一遍播放器，再拿 DevTools 的 React 组件树对照 hook 里的 `useState/useRef/useEffect` 和子 Hook，比硬读快得多。

**③ 上传**

- 入口 `pages/UploadPage.tsx`（460 行）：负责状态、文件选择、把各个展示区拼起来；
- 展示区已拆分：`pages/upload/UploadAuthGate.tsx`（口令卡片）、`UploadDropZone.tsx`（拖拽 + 选择来源）、`UploadSections.tsx`（扫描进度 / 完成卡片 / 上传队列 / 失败列表，内部的 `UploadItemRow` 让队列和失败列表共用同一条渲染逻辑）；
- 状态和逻辑都在 `pages/upload/useUploadQueue.ts:58`、`transfer.ts`、`api/upload.ts`；
- 全局队列和悬浮进度条在 `pages/upload/UploadQueueContext.tsx`；
- 建议先读后端 `src/api/upload/`（第二站方法），再回头看前端，因为协议约定更清楚。

### 5.6 样式体系（读的时候当成「覆盖层」而不是「代码」）

`web/src/main.tsx` 里的 import 顺序就是层叠顺序，后面的覆盖前面的：

```
全局：tokens.css → base.css → features.css → theme.css → styles-appletv.css
→ styles-apple.css → components.css → orbit.css（最终覆盖层，约 8850 行）
按路由懒加载（chunk CSS，首次进入该路由时加载，仍排在 orbit.css 之后生效）：
  styles/admin.css        由 pages/Admin.tsx 引入
  styles/upload-orbit.css 由 pages/UploadPage.tsx 引入（原 orbit.css 第 13 节 + 第 41 节）
```

- **不要通读 CSS**。改某个界面时用浏览器 DevTools 选元素、看命中的类名，再 `grep` 类名定位即可。
- `orbit.css` 文件头有**章节索引**（1 主题变量 / 2 全局基础 / … / 32 圆形图标按钮等），可以按小节标题跳读。注意：文件头注释里不要出现 `*/` 的嵌套（会提前闭合 CSS 注释，导致构建失败——踩过）。
- 首页样式在拆出 admin（约 4.7KB gzip）与上传（约 5.0KB gzip）后为 60KB gzip（原 67.7KB，下降约 11%）；30% 目标需要继续拆 `orbit.css` 里与详情 / TV / 列表全局共用的规则，风险高，需要先有截图回归兜底，见 `ROADMAP.md`。

---

## 6. Rust 侧值得单独学的 8 个模式

读代码时顺便留意，这些是项目里做得比较扎实的地方：

1. **Composition Root**：`src/core/state.rs:72` 手动装配全部依赖，没有魔法宏，依赖图一眼可见。
2. **`task_local!` + Drop 守卫埋点**：`crates/sg-timing`（`src/utils/timing.rs` re-export），请求上下文随 async 任务走，函数入口放一个 `Step` 就自动计时。按 key 的异步互斥锁同样抽成了 `crates/sg-singleflight::KeyedLock`（缩略图生成与分片上传共用）。
3. **把规则写进 SQL 而不是事后过滤**：`visible_media_condition` / `not_hidden_condition`（`src/repository/mod.rs`），保证 `limit+1` 游标分页不失真。
4. **游标分页枚举 → SQL 片段**：`StreamFilter` + `filter_condition`（`src/repository/mod.rs`），媒体与帖子两路各自过滤、业务层归并。
5. **RAII 守卫做配额 / 并发槽位**：`QuotaReservation` 的 `Drop`（`src/service/upload/mod.rs:51`）、上传并发信号量 `acquire_slot()`。
6. **`Semaphore` 控制外部进程并发预算**：`src/client/ffmpeg.rs` 按 CPU 核数取 1~4，防止扫描/转码同时拉满机器。
7. **HTTP Range + `ReaderStream` + ETag/If-Range**：`src/utils/stream.rs` + `src/api/media.rs:320`，视频拖动进度条和缓存都靠它。
8. **`AppError` → `IntoResponse`**：`src/core/error.rs`，业务错误集中映射状态码与五位业务码，内部错误只落日志。

另外两个小技巧：
- `bootstrap/lifecycle.rs` 的 `acquire_instance_lock` 用 `std::fs::File::try_lock`：进程崩溃后操作系统自动释放锁，残留的 `locked` 文件不会阻塞下次启动。
- `src/service/trash/health.rs` 把目录遍历（WalkDir）放进 `tokio::task::spawn_blocking`，不占 async 工作线程。

---

## 7. 本轮已完成的拆分与注释（2026-12-26）

原则：**只搬代码、不改行为、不改对外接口**；测试模块统一放到各自目录的 `tests.rs`（项目里 `auto_tag/tests.rs` 已有先例）；每拆一个文件就补「本文件负责什么 / 为什么这么写」的注释。

### 7.1 Rust（精简版 4 个核心文件 + config）

| 原文件 | 拆分后 | 说明 |
| --- | --- | --- |
| `src/core/config.rs`（512 行，`from_env` 约 240 行） | `src/core/config.rs`（671 行，含文档） | `from_env` 只做编排，拆成 `resolve_cwd` / `resolve_media_dir` / `resolve_data_dir` / `parse_port` / `parse_deploy_mode` / `parse_passwords` / `parse_bind_ip` / `parse_trusted_proxies` / `parse_limits` / `parse_web_settings` / `parse_https_settings` / `find_tools` 分组函数 |
| `src/bootstrap.rs`（571 行） | `src/bootstrap/mod.rs`（45）+ `logging.rs`（123）+ `lifecycle.rs`（219）+ `servers.rs`（142）+ `shutdown.rs`（104）+ `tests.rs`（30） | `run()` 只编排；日志 / 生命周期 / 额外服务 / 退出各归其位 |
| `src/api/upload.rs`（474 行） | `src/api/upload/mod.rs`（62）+ `session.rs`（102）+ `direct.rs`（281）+ `chunk.rs`（129） | 路由表 / 鉴权会话 / 小文件直传 / 分片 四个关注点分开 |
| `src/api/admin/data.rs`（392 行） | `src/api/admin/data/mod.rs`（23）+ `hidden_trash.rs`（98）+ `backups.rs`（160）+ `media_health.rs`（178）+ `tests.rs`（15） | `mod.rs` 统一 `pub(super) use` 再导出，`api/admin/mod.rs` 路由表零改动 |
| `src/service/trash.rs`（437 行） | `src/service/trash/mod.rs`（85）+ `recycle.rs`（240）+ `missing.rs`（55）+ `health.rs`（101）+ `tests.rs`（11） | 回收站生命周期 / 缺失文件 / 健康概览（原 `health()` 混在 trash 里，已单独拆出） |

> 拆分中遇到的一个 Rust 细节（值得学）：把 `api/admin/data.rs` 改成目录模块后，子模块里的 `pub(super) async fn` 不能被父模块 `pub(super) use` 再导出（会报 E0364「private, and cannot be re-exported」）——子模块处理器需写成 `pub(crate)`，父模块再用 `pub(super) use` 收窄可见性。`handlers` 参数类型（`PasswordBody` / `CheckBody` / `ChunkInitBody` / `SimilarQuery` / `BatchTrashBody`）的可视性也必须不小于 handler。

### 7.2 前端

| 原文件 | 拆分后 | 说明 |
| --- | --- | --- |
| `pages/Timeline.tsx`（1029 行） | `Timeline.tsx`（677 行）+ `timeline/preferences.ts`（109）+ `DensityPopover.tsx`（134）+ `MobileToolsSheet.tsx`（188）+ `useMediaSelection.ts`（157）+ `usePullToRefresh.ts`（62） | 偏好读写、两个弹层、多选批量操作、下拉刷新手势各成一个模块 |
| `components/video/useVideoPlayer.ts`（495 行） | `useVideoPlayer.ts`（241 行门面）+ `useUiVisibility.ts`（53）+ `usePlaybackControls.ts`（173）+ `useProgressBar.ts`（93）+ `useFullscreenPip.ts`（66）+ `usePlayerGestures.ts`（209） | 对外返回结构完全不变，`VideoPlayerImpl.tsx` 零改动 |
| `pages/upload/UploadSections.tsx`（513 行） | `UploadSections.tsx`（321）+ `UploadAuthGate.tsx`（54）+ `UploadDropZone.tsx`（166） | 同时抽出 `UploadItemRow`，队列列表和失败列表不再各写一份相同的行渲染 |
| `pages/admin/data/DataSections.tsx`（484 行） | `DataSections.tsx`（167 行编排）+ `cards/{HealthStats,QrCard,SimilarCard,BackupCard,DuplicatesCard,MissingCard,TrashCard}.tsx` | 每张卡片一个受控组件，`DataSectionsProps` 签名不变 |
| `web/src/styles/orbit.css`（约 8850 行） | 原文件 + 文件头章节索引 | 不拆规则，只加索引和覆盖关系说明 |

### 7.3 仍偏大但本轮刻意不拆的文件

- `web/src/pages/MediaDetail.tsx`（507 行）、`web/src/pages/AdminAutoTag.tsx`（447 行）、`AdminCollections.tsx`（428 行）、`useUploadQueue.ts`（405 行）——第二批候选，感兴趣的领域可单独再拆。
- `src/service/collection.rs`（481 行）、`src/http/router.rs`（395 行）、`src/service/auth.rs`（437 行含测试）、`src/service/scanner/scan.rs`（`process_file` 内部较长）、`src/client/ffmpeg.rs`、`src/service/upload/chunk.rs`——标准版 / 彻底版的候选，见第 9 节。
- `src/repository/post.rs`、`repository/collection.rs`：纯 SQL 方法集合，拆开只是把 `impl` 块切开，收益低。
- `src/service/live/extract.rs`：字节级解析工具函数，已内聚。

---

## 7.4 第二轮：工程化 / 测试 / 性能（2026-12-26）

用户拍板 7 个决策点后的完整实施：**全平台 Release、接受 Biome 全量格式化、E2E 并入现有 CI 并提前、增量扫描一次做全、缩略图三档（320/640/1280）、做 CSS 拆分、审计告警当次修**。

| 方向 | 完成项 | 关键文件 / 命令 |
| --- | --- | --- |
| CI | 新增 Windows job（clippy + test，覆盖 `cfg(windows)`）、MSRV job（`1.100.1` 的 `cargo check --all-targets`）、`npm audit --omit=dev --audit-level=high` + `cargo audit`（忽略项见 `.cargo/audit.toml`） | `.github/workflows/ci.yml`、`.cargo/audit.toml` |
| 发布 | `v*` tag 自动构建 Windows x64 / Linux x64 / macOS aarch64 / macOS x86_64 压缩包并发布 GitHub Releases；tag 必须与 `Cargo.toml` 的 `version` 一致 | `.github/workflows/release.yml` |
| 依赖 | 新增 Dependabot（Cargo / npm / GitHub Actions）；审计发现 2 个漏洞并修复：sqlx 0.8 → 0.9.1（动态 SQL 按新 API 显式包 `sqlx::AssertSqlSafe`，60 处）、libsqlite3-sys 0.30 → 0.40（CVE-2026-119375）；`chrono` unmaintained 告警记录豁免 | `Cargo.toml`、`Cargo.lock`、`src/repository/**`、`.cargo/audit.toml` |
| 版本信息 | `build.rs` 注入 git sha / describe / 构建时间；`/api/health` 与后台健康概览展示 | `build.rs`、`src/api/mod.rs`、`src/service/trash/health.rs`、`HealthStats.tsx` |
| tokio | `features = ["full"]` 收敛为显式 9 个特性（rt-multi-thread / macros / net / fs / io-util / sync / time / process / signal） | `Cargo.toml` |
| Biome | lint + format + import 排序；`npm run lint` 进 CI；修掉真实问题：`MediaCard` 在 Hook 之前提前 `return null`（Rules of Hooks 违规）、`AdminData` forEach 返回值、进度条 slider 加 `tabIndex`；`useExhaustiveDependencies`、部分 a11y 规则下调为 warn（107 条，后续逐步清理） | `web/biome.json`、`web/src/**` |
| 前端测试 | jsdom + Testing Library + `@vitest/coverage-v8`；新增 9 个测试文件：偏好读写、下拉刷新、多选批量操作、上传队列（并发 2 / 401 / reset / retryFailed）、`useInfiniteFeed` / `useInfiniteMedia`、`useUiVisibility`、`usePlaybackControls`、`api/client` 异常分支 → 15 文件 66 项 | `web/src/**/*.test.ts(x)`、`web/src/test/setup.ts` |
| E2E | Playwright 5 条冒烟：首页、上传 PNG → 时间轴、详情 / 主题切换 / 搜索面板、TV、后台口令门；并断言上传 / 后台路由的 CSS chunk 按需加载 | `web/playwright.config.ts`、`web/e2e/{smoke.spec.ts,start-server.mjs,fixture.mjs,paths.ts}` |
| 后端测试 | 新增 `tests/api/robustness.rs`（Range/If-Range/304/安全头、损坏备份导入清理、重定位路径穿越/魔数、并发移入回收站、响应式缩略图）与 `tests/api/incremental.rs`（增量新增/修改/删除/恢复/改名/忽略）→ 89 单测 + 35 集成 | `tests/api/{robustness,incremental}.rs`、`tests/api/main.rs` |
| 增量扫描 | watcher 收集相关路径（`relevant_paths`）并防抖合并 → `ensure_scan_soon_paths` → `run_scan_incremental`（新增 / 修改 / 删除标记缺失 / 改名新旧路径）；溢出 / 目录事件 / `need_rescan` 退回全量；扫描期间路径并入 `pending_paths` 补跑；连续目录跳过规则统一 | `src/service/watcher.rs`、`src/service/scanner/{mod,scan}.rs` |
| 缩略图档位 | `GET /api/media/{id}/thumb?w=320\|640\|1280` 懒生成（singleflight、解码预算、独立 ETag）；前端 `MediaCard` 用 `srcSet` + `sizes`（Timeline 传格子宽度），TV 的 backdrop / poster 用 1280 档 | `src/service/thumbnail.rs`、`src/api/media.rs`、`web/src/api/media.ts`、`MediaCard.tsx`、`TvPage.tsx` |
| 基准与索引 | `examples/bench_queries.rs`（10 万条合成媒体）；发现查询规划器选错索引（`idx_media_live_companion` + 临时 B 树）→ `INDEXED BY idx_media_visible_taken` + 行值游标 `(taken_at, id) < (?, ?)` + `migrations/0013` 归档表达式部分索引（结果见下表） | `examples/bench_queries.rs`、`migrations/0013_timeline_partial_indexes.sql`、`src/repository/{mod.rs,media/queries.rs}` |
| CSS 按路由拆 | `admin.css` 改为 `Admin.tsx` 引入（Admin chunk）；上传页两段样式（原 orbit.css 第 13 / 41 节，全部 `.upload*` / `.staged*` 类名）拆到 `styles/upload-orbit.css` 由 `UploadPage.tsx` 引入；首页 CSS 398KB→347KB（gzip 67.7KB→60.1KB，-11.3%），Admin/Upload chunk CSS 约 4.7 / 5.0KB gzip 按需加载 | `web/src/styles/upload-orbit.css`、`web/src/styles/orbit.css`、`web/src/pages/{Admin,UploadPage}.tsx`、`web/src/main.tsx` |
| 缓存审计 | 缓存头 / 条件请求矩阵写入 `docs/CONFIGURATION.md` | `docs/CONFIGURATION.md` |
| 可观测性 | `/api/health` 与后台健康概览增加数据库 / WAL 体积 | `src/api/mod.rs`、`src/service/trash/health.rs`、`HealthStats.tsx` |

> C4 说明：计划定的验收门槛是「首页 CSS gzip 下降 ≥30%」。实测拆出 admin.css 与上传页专属样式后为 **-11.3%**；剩余大头 `orbit.css`（约 9500 行）里的详情 / TV / 列表 / 首页规则全局共用，继续硬拆需要截图回归兜底，因此本轮保留安全部分并在 ROADMAP 记录后续方向。

### 大库基准（10 万条合成媒体，`cargo run --release --example bench_queries -- 100000 20`）

| 查询 | 修复前 p50 | 修复后 p50 |
| --- | --- | --- |
| list_stream 首屏 | 119.4ms | 0.42ms |
| list_stream 首屏 + 排除隐藏设备 | 125.4ms | 0.41ms |
| list_stream 游标翻页（第 2 页） | 111.4ms | 0.35ms |
| list_stream 正序首屏 | 18.5ms | 0.35ms |
| list_page 首屏 | 108.6ms | 0.34ms |
| archive_counts（归档统计） | 75.1ms | 29.9ms（覆盖索引扫描，仍有优化空间） |
| on_this_day_years（那年今日） | 0.21ms | 0.17ms |
| latest | 67.3ms | 0.05ms |
| neighbors（详情左右切换） | 79.7ms | 0.10ms |
| paths_created_between（今天新增） | 15.4ms | 0.33ms |

修复后查询计划：`list_stream` 首屏 `SCAN media USING INDEX idx_media_visible_taken`（直接按索引顺序，无临时 B 树；带游标时为 `SEARCH ... (taken_at<?)`）；`archive_counts` 当时为 `SEARCH media USING INDEX idx_media_visible_archive`（GROUP BY / ORDER BY 免临时 B 树，但仍需扫描全部可见行索引项）。

### 7.5 第三轮：100 万级基准与启动横幅（2026-12-28）

| 方向 | 完成项 | 关键文件 |
| --- | --- | --- |
| 归档预聚合 | 100 万条媒体下 `archive_counts` 为 O(N) 索引扫描（p50 490.8ms）→ 新增 `media_archive_counts` 预聚合表，由 `media` 的 INSERT / UPDATE / DELETE 触发器增量维护（覆盖软删 / 恢复 / 年月变更 / Live 伴生 / 物理删除）；带 `exclude_viewer` 时减去该设备隐藏条数；删除不再使用的 `idx_media_visible_archive`。结果 p50 490.8ms → 0.096ms，100 万条写入 55s → 39s | `migrations/0014_archive_counts_summary.sql`、`src/repository/media/queries.rs`、`tests/api/archive_counts.rs` |
| 启动横幅 | 新增 Rocket 风格启动横幅：ASCII 大标题 + 四组参数表（运行环境 / 网络与协议 / 存储与外部工具 / 后台任务与功能），交互式终端带 ANSI 颜色（Windows 自动开启 VT），`NO_COLOR` / `TERM=dumb` / 非 TTY 退化为同布局纯文本；`SHIGUANG_LOG_FORMAT=json` 输出一条结构化「拾光已就绪」事件；启动步骤逐条 `info` 日志降为 `debug`（告警 / 错误保持原级别） | `src/bootstrap/banner.rs`、`logging.rs`、`lifecycle.rs`、`servers.rs`、`mod.rs`、`src/service/{watcher,scanner,backup}` |

**100 万条基准结果**（`cargo run --release --example bench_queries -- 1000000 20`）：

| 查询 | 优化前 p50 | 优化后 p50 |
| --- | --- | --- |
| archive_counts（归档统计） | 490.8ms | 0.096ms |
| list_stream 首屏 / 翻页 / 正序 | 0.57~0.67ms | 0.31~0.36ms |
| list_page 首屏 | 0.61ms | 0.32ms |
| latest / neighbors | 0.07~0.13ms | 0.04~0.07ms |
| on_this_day_years | 0.84~0.96ms | 0.73~0.76ms |
| paths_created_between（今天新增） | 5.1ms | 3.4ms |

> 当前测试规模：95 单测 + 37 集成（新增 `tests/api/archive_counts.rs` 与 `bootstrap/banner.rs` 测试）。

---

## 8. 优化观察点（第二轮核实后的结论）

**Rust 后端**

- **`unwrap/expect`**：非测试代码只有 1 处（`core/state.rs` 的启动期不变量，已补注释）；其余约 104 处都在 `#[cfg(test)]` 测试模块里。
- **查询计划（已发现并修复）**：10 万条数据时，`deleted_at IS NULL AND live_companion_of IS NULL ... ORDER BY taken_at DESC, id DESC` 被规划器选到 `idx_media_live_companion` + 临时 B 树排序（尽管迁移 0012 已有部分索引 `idx_media_visible_taken`）。修复：`INDEXED BY idx_media_visible_taken` + 行值游标 + 0013 归档表达式部分索引，时间轴首屏从 ~119ms 降到 <几 ms（见上表）。100 万条时归档统计仍随行数线性变慢（~491ms），0014 改为预聚合表 + 触发器维护后降至 ~0.1ms（见 7.5 节）。
- **依赖安全**：`cargo audit` 发现的 sqlx 0.8 传递依赖 `libsqlite3-sys 0.30` 漏洞与过期 `rsa` 条目已通过升级 sqlx 0.9.1 + libsqlite3-sys 0.40 解决；只剩 `chrono` unmaintained 告警（无修复版本，迁移 `time` 列为后续事项）。
- **扫描**：新增事件级增量扫描（全量 / 增量双模式）；删除 / 改名事件已覆盖，改名后新路径可能按内容哈希自动重新定位（沿用原 id）。

**前端**

- 测试从 6 个纯函数文件扩展到 16 个文件 70 项（Hook / 组件级），E2E 5 条冒烟已进 CI。
- Biome 已接管 lint / format / import 排序；剩余 107 条 warn（a11y 语义标签、点击事件的键盘处理、`useExhaustiveDependencies` 等）列为后续渐进清理。
- CSS：首屏 CSS gzip 67.7KB → 60.1KB；`orbit.css` 仍是最需要持续治理的大文件（约 8850 行）。
- 响应式缩略图：三档已上线并用于网格 `srcSet` 与 TV；仍可继续评估视频预览预热等。

**工程化**

- CI：ubuntu 全量 + windows + msrv + npm/cargo audit；Release 全平台产物；Dependabot 每周检查。
- 测试基线：Rust 95 单测 + 37 集成；前端 16 文件 70 项；E2E 5 条；`cargo audit` 0 漏洞（1 条已记录豁免的 unmaintained 告警）。

---

## 9. 建议的下一步

1. 按第一站 → 第二站读一遍（约 75 分钟），把看不懂的行号记下来。
2. 回来找我，我可以按你的问题**逐行讲解**对应代码，或继续补某个函数的注释。
3. 想继续拆的话，第二批候选（先确认再动）：
   - 标准版 Rust：`service/collection.rs`、`http/router.rs`（静态资源托管 vs 中间件）、`service/auth.rs`；
   - 彻底版 Rust：`client/ffmpeg.rs`（参数构造纯函数）、`service/upload/chunk.rs`、把 `scanner/scan.rs` 的 `process_file` 拆成「新文件入库 / 已存在更新 / 派生文件」几个私有函数；
   - 前端：`MediaDetail.tsx`、`useUploadQueue.ts`、`AdminAutoTag.tsx`、`AdminCollections.tsx`。
4. 后续优化方向（已写入 `ROADMAP.md`）：E2E 截图回归 + 继续拆 `orbit.css`、GET 短期 SWR 缓存、上传跨刷新队列、前后端类型自动生成、渐进清理 Biome warn。
