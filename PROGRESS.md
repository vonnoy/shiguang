# 拾光（shiguang）进度 & 续接提示

> 最后更新：2026-12-21。新 session 先读本文件与 `README.md`，再按需查看源码；项目概览与快速开始以 `README.md` 为准，环境变量 / API 摘要 / 已知限制见 `docs/CONFIGURATION.md`，部署与学习见 `DEPLOYMENT.md` / `LEARNING.md`；本文件只记录状态、约定、验证与变更要点。

## 当前状态

- **git 仓库已初始化**：`main` 分支包含基线提交（`e3fef24`）与 2026-12-21 全部优化 / 界面 / 修复提交（原 `optimize/round1` 已快进合并并删除）；`.gitignore` 忽略 `/data`、`/uploads`、`/tools/ffmpeg`、`/target`、`/target2`、`/web/dist`、`/web/node_modules`、`/web/data`、`/web/uploads`、`.env`、`/shiguang.exe`、`*.log`。未接远程仓库 / CI（用户明确暂不接 CI）。
- 根目录 `shiguang.exe` 为最新 release 构建（`lto = "thin"` + `codegen-units = 1` + `strip`）；`web/dist` 为最新前端构建产物；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（87 单测 + 29 集成）、`npm test`（22 项）、`npm run build` 全通过。
- **后端**：分层 `api → service → repository`，`models/` 按领域拆模块；`service` 下 scanner / upload / post / auto_tag / backup / proxy / live 与 `api/admin/`、`repository/media/`、`tests/api/` 均已模块化。SQLite WAL + 迁移 `0001~0012`（0012 为性能索引 + 互动孤儿清理触发器），启动 `quick_check`、迁移前快照、运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint、退出收尾、单实例锁。
- **模块分组**：`src/` 根目录只保留 `main.rs`（8 行入口，调用 `shiguang::bootstrap::run().await`）/ `lib.rs` / `bootstrap.rs`；`core/`（config / error / state）、`http/`（router / http3 / tls / client_ip）、`utils/`（stream / timing），`lib.rs` re-export 旧模块路径保持兼容。
- `src/bootstrap.rs` 承载 `run()` 步骤编排，每个初始化 / 收尾封装成独立函数（`init_tracing / init_crypto / load_config / prepare_data_dir / apply_pending_backup / open_database / build_state / build_app / bind_http / start_extra_servers / serve / shutdown_gracefully`）。安全、上传、备份、代理、搜索、互动、HTTP/3 等见 README / docs/CONFIGURATION.md。
- **前端**：React 19 + TS + Vite 8 + `lucide-react` + `motion`；`styles/orbit.css` 倒数第二加载（星轨双主题、液态毛玻璃、时段背景 + 胶片颗粒、各页面最终覆盖，含年月跳转 2.0 / 搜索浮层 / 上传页 / TV 稳定性等编号到 41），`styles/admin.css` 最后加载（后台 Orbit Admin 覆盖层）。`theme.tsx` 写入 `data-theme / data-theme-mode / data-text-size / data-daypart`。页面与组件拆分：`VideoPlayer`（hooks/impl/types）、`UploadPage`（transfer/sha256/useUploadQueue/UploadQueueContext/UploadSections）、`MediaDetail`（usePhotoGestures/parts）、`TvPage`（tv/TvControls/useTvInput）、`Timeline`（layout/ArchivePanel）、`DisplaySettings`（Content 复用给移动端更多抽屉）、`components/ui/{Sheet,ActionSheet,Toast,useDialogFocus}`。
- **界面要点**：深空影院（dark）/ Apple 浅色（light）双主题 + 大字模式；顶栏（桌面完整工具 + 4 档网格密度菜单，手机仅品牌 + 搜索 + 更多抽屉）；手机底部 4 等分 Tab；首页网络中英文语录 + Hero + 内容架；搜索浮层（毛玻璃面板 + 胶囊玻璃搜索栏）；年月跳转（年份轨道 + 月份密度热力格）；详情当前图片毛玻璃背景 + 圆角与边缘发光 + 桌面侧栏 / 手机操作条 + 移动端视频滑动切换；TV 全屏 contain、Ken Burns、AnimatePresence 交叉过渡、悬浮自动隐藏毛玻璃控制栏（大图经 3840px 显示代理）；一起看同款影院风格；家庭页片单 + 动态；上传页（原画质上传 · 玻璃拖放区 · 待上传宫格 · 进度环 · 重试失败项）；后台 Orbit Admin（深蓝底 + 琥珀 / 白底 + 苹果蓝，无毛玻璃 / 关键帧动画）。

## 约定（不要改）

- 架构：`api`（不写 SQL）→ `service` → `repository`；新查询带 `visible_media_condition`（`deleted_at IS NULL AND live_companion_of IS NULL`）。
- 技术：Rust edition 2024 / 1.100.1；axum 0.8 显式 features；tokio full；React 19 + TS + Vite；依赖只用 USTC / npmmirror；无外部 CDN；无 Python；ffmpeg 在 `tools/ffmpeg/`。
- 界面：浏览者端不出现标签 / 整理概念；原文件不可改（上传原字节落盘；缩略图 `data/thumbs/`、代理 `data/proxies/`、实况 `data/live/`、回收站 `data/trash/`）。已发布迁移不可修改。
- 数据目录：`data/`、`uploads/` 是用户真实数据，**不要删**；`web/data`、`web/uploads` 为旧误启动备份（未确认归属，保留由用户手动处理）。
- 版本管理：小步提交，提交信息说明改了什么与为什么；`main` 保持可发布状态，后续功能 / 优化可在分支上做、验证通过后合回 `main`。
- 构建 / 验证：结论必须实跑，未验证单列；临时文件放项目外（`%TEMP%`）并清理；前端改动先 `cd web && npm run build`；release 从项目根构建并复制根目录（占用时 `CARGO_TARGET_DIR=target2`，不杀用户进程）；每轮更新 `README.md` + `PROGRESS.md`（保持精简，不堆叠重复 changelog），涉及部署 / 学习内容同步 `DEPLOYMENT.md` / `LEARNING.md`。

## 验证记录

- **最终全量验证（2026-12-21）**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（87 单测 + 29 集成）通过；`npm test`（6 文件 22 项）、`npm run build` 通过。分片幂等重传 / 409 冲突续传 / 上传进度回调均有单测或集成测试覆盖。
- **前端构建（2026-12-21）**：主 chunk 已拆分为 `react` 257KB / `motion` 156KB / `index` ~96KB / `vendor` 64KB / `icons` 15KB（gzip 后分别约 82 / 55 / 27 / 20 / 5 KB）；静态资源与 API 响应自动 br/gzip。
- **冒烟（2026-12-21，临时数据目录 + 临时端口，验证后已清理）**：`/` 协商 `br` / `gzip` 并带 ETag，`If-None-Match` 返回 304；`/assets/react-*.js` 带 `immutable` 缓存；`/api/health` JSON 同样 gzip；release exe（embed 与 static 两种模式）均验证。
- **界面重构截图核对（2026-12-21，无头 Edge CDP + 临时数据副本，验证后已清理）**：年月跳转面板桌面 / 手机、深 / 浅主题、选中月份自动定位（年份轨道同步高亮）；管理后台深 / 浅主题 × 待整理 / 数据 / 帖子（含编辑）/ 合集 / 自动打标 / 时间轴 / 被隐藏 与登录页；搜索浮层毛玻璃；上传页深 / 浅主题与手机端。
- **上传流程端到端（2026-12-21，无头 Edge CDP + 临时数据/媒体目录，验证后已清理）**：`DOM.setFileInputFiles` 选 5 张 jpg + 1 个 5MB mp4（走分片），待上传 6 项 → 上传中限速截图 → 完成页「已添加 6 个，其中 1 个重复已复用」，文件全部落到临时媒体目录；重复上传全部命中秒传 / 复用。
- **耗时追踪冒烟（2026-12-21，debug exe + 临时目录，`RUST_LOG=shiguang::timing=debug` 且阈值设为 1ms / 50ms）**：`GET /api/home`、`/api/media`、`/api/archive` 日志按 `request_id` 串起 `api::* → service::* → repository::*` 步骤与 `elapsed_ms`，请求完成行带 `route` 模板（`/api/home` / `/api/media` / `/api/archive`）、`status`、`elapsed_ms`，超阈值以 warn 输出「慢步骤 / 慢请求」；中间件包装函数不计入步骤避免重复计时。
- **TV / 显示代理（2026-12-21）**：动画已还原为 Ken Burns + 进出场缩放；大图显示代理由集成测试 `oversized_photo_gets_bounded_display_proxy` 验证（4608×3072 → 代理 3840×2560 JPEG，原 `/file` 仍为 4608×3072）；视频预览 v4 规格用 ffmpeg 实测 3840×2160 → High@5.1、2160×3840 → 1216×2160 High@5.0。无头环境无法复现真机 GPU 黑线，**3840 代理在电视真机的复测仍需用户确认**。
- **上传链路根因定位与修复（2026-12-21，iPhone iOS 18 Safari 诊断页实测）**：fetch / XHR 内存 Blob 4MB 分片 0.2–0.5s 正常；XHR 发送相册视频 `File.slice()` 时请求体 255ms 传完但响应停在 readyState=3、`onload` 不触发（每片固定等 60s 响应超时后 abort 重发，5 片后失败）；改为先 `arrayBuffer()` 读入内存再发内存 Blob 后用户实测正常。诊断页临时上传的媒体行与文件已清理。
- **历史记录（2026-12-17）**：`cargo test` 74 单测 + 23 集成测试；Vitest 20 项；无头 Edge CDP 核对首页 / 搜索 / 年月跳转 / 详情 / 家庭 / 上传口令门 / 后台 / TV / 一起看 / 更多抽屉 / 网格密度菜单 / 时段背景 / 液态毛玻璃（详见 git 历史与 README 功能说明）。
- **未验证 / 待真机**：真实 iPhone Safari 相册多选（含多视频导出等待体验）/ 录像 / 全屏旋转 / Live Photo；Android / 电视 / 遥控器 / Safari / Firefox；TV 大图黑线真机复测；关闭 Windows 控制台窗口后日志出现「已退出」；桌面 Edge 竖屏视频黑屏复测；HEIF EXIF/GPS 与非标准 Motion Photo；10 万级性能基准（用户明确排除）。

## 变更要点（2026-12-21 优化轮）

- **预览分辨率提升（同日）**：照片显示代理最长边 2560 → 3840px；视频预览代理从 1920×1080 Main@4.0 提升到最高 3840×2160（4K UHD）H.264 High（level 由 x264 按分辨率自动选择）/ 30fps；`preview_dimensions_ok` 上限同步改为 3840×2160；`PROXY_SCHEME_VERSION` 3 → 4 且照片代理路径也带版本后缀，旧代理缓存自动失效并按需重新生成。
- **耗时日志专业化 & 上传跨页续传（同日）**：`timing.rs` 改为结构化事件日志（`event = step.completed / step.slow / http.request.completed / http.request.slow`，字段 `duration_ms / duration_us / threshold_ms / http_method / http_route / http_target / http_status / scheme / client_ip / request_id`，`RequestStarted` 扩展供分片接口拆分 `receive_ms` 网络传输与 `process_ms` 落盘耗时）；上传队列上移到 `UploadQueueProvider`（挂在 `ViewerGate` 与路由之上，避免切页 / 口令检查重建组件树时卸载），切页不再卸载 / 中止上传，非上传页显示全局进度胶囊（窗口上方居中，跟随双主题毛玻璃材质 + 进度条），上传期间申请 Screen Wake Lock 防止手机自动锁屏挂起上传，只有主动取消 / 重置才调用 `DELETE /api/upload/chunk/{id}`；iPhone iOS 18 Safari 直接把相册视频 `File.slice()` 作为 XHR 请求体时，请求体能秒传完但响应停在 readyState=3、`onload` 不触发（每片固定等 60s 响应超时后 abort 重发，5 片后失败，实测诊断页定位）；修复为分片先 `arrayBuffer()` 读入内存再包成内存 Blob 发送（4MB 分片约 0.2s 完成且响应正常）；分片上传改用 XHR 进度 + 无进度停滞看门狗（分片 120s 无进度才中断，不再用 45s 固定总超时误杀慢网 / iPhone 相册导出等待；分片大小 8MB → 4MB），`chunk init` 支持重试；服务端分片追加支持幂等重传（偏移已前进且内容一致直接返回当前偏移），其它不连续偏移返回 409 由客户端重新 init 对齐续传。
- **模块归档（同日）**：`src` 根目录文件按能力收进文件夹——`bootstrap.rs`（启动编排）、`core/{config,error,state}`、`http/{router,http3,tls,client_ip}`、`utils/{stream,timing}`；`lib.rs` 保留 `shiguang::config` / `router` / `stream` / `timing` 等旧路径 re-export，测试与文档同步。
- **工程收尾（同日）**：启动流程重构为 `src/bootstrap.rs`（`run()` 逐步骤调用各初始化函数），`src/main.rs` 只保留 `#[tokio::main] fn main() { shiguang::bootstrap::run().await }`；`README.md` 改写为开源项目风格（徽章 / 功能 / 快速开始 / 架构 / 文档导航 / 开发测试 / License 占位），原环境变量表、API 摘要与完整已知限制移入新增的 `docs/CONFIGURATION.md` 并在各文档互相链接；`PROGRESS / LEARNING / DEPLOYMENT / .env.example` 同步对齐。
- **请求链路耗时追踪**：新增 `src/utils/timing.rs`（task-local request_id + `Step` 守卫）与 `SHIGUANG_SLOW_STEP_MS`（默认 100）/ `SHIGUANG_SLOW_REQUEST_MS`（默认 500）；api handler / service / repository 共 370+ 个 async 函数自动埋点；`request_context` 所有 `/api/*` 请求记 info（含 route 模板与总耗时）、超阈值记 warn「慢请求」；步骤默认 debug、超阈值 warn「慢步骤」，`RUST_LOG=shiguang::timing=debug` 可看完整链路。
- **首屏交付**：`tower-http` 启用 br/gzip 压缩（文本 / JSON 自动压缩，图片视频自动跳过）；嵌入静态资源零拷贝 `&'static [u8]` + 内容 ETag/304 缓存（Static 模式按 mtime+size）；前端 Vite `codeSplitting` 拆分 react / motion / icons / vendor；`MediaCard` / `PostTile` / `HomeSections` memo 化、卡片操作菜单首次打开才挂载、年月归档首次打开面板时才请求；图片 `decoding="async"`。
- **后端热路径**：首页聚合独立查询 + 各年份「那年今日」并行；扫描开始一次载入 path → 媒体行索引；上传落盘时的 SHA-256 写入共享缓存，扫描入库直接复用（大小一致才采信）；`FfmpegClient` 全局并发预算（CPU 核数 1~4）；视频缩略图优先取第 1 秒（失败回退第 0 帧）。
- **可靠性与安全**：备份清单记录数据库迁移版本，恢复 / 启动应用时拒绝来自更新版本的备份（旧备份缺字段仍兼容）；CSP `connect-src` 收敛到同源 + 三个实际外部服务；CORS 启用 `allow_credentials` 并显式列头（前端跨域部署 `credentials: include`）；媒体支持 `If-Range`；运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint；Windows 控制台关闭 / 注销 / 关机触发优雅退出（缩短后台等待窗口）。
- **前端可访问性 / 工程**：新增 `useDialogFocus`（Sheet / 搜索浮层 / 年月面板焦点移入、Tab 循环、关闭还原）；路由级 `ErrorBoundary`（按路径重置）；初始化 git 仓库并建立基线；release 配置加 `lto = "thin"`、`codegen-units = 1`、`strip = true`。
- **界面重做**：年月跳转面板改为「年份轨道 + 月份密度热力」——4×3 月份格、底部密度条（年内归一化）、琥珀 / 蓝渐变高亮当前月、空月幽灵卡、骨架屏 / 空态、回到最新、Portal 挂 body 修复手机 Tab 栏遮挡、打开定位当前年份；搜索浮层改为同套毛玻璃材质（深蓝玻璃 + 琥珀光晕 / 通透白玻璃渐变、胶囊玻璃搜索栏、底部键盘提示、手机全屏毛玻璃页）；管理后台新增 `styles/admin.css`（最后加载）对齐星轨基调：深色深蓝底 + 琥珀、浅色白底 + 苹果蓝，侧栏 / 顶栏 / 卡片 / 按钮 / 分段控件 / 统计卡 4 列 / 横向二维码卡 / 登录页重做，修复浅色帖子列表深色头与合集编辑面板深色残留，后台仍禁用毛玻璃与关键帧动画。
- **TV 黑线修复**：首轮仅关闭大图缩放动画无效（仍复现）→ 还原全部 TV 动画；二次定位为超大纹理被电视 GPU 拆块：最长边 > 2560 的照片（GIF 除外）走显示代理生成 2560px JPEG（后续已提升到 3840px，见上方「预览分辨率提升」；普通大图 image crate 解码 + EXIF 方向转正，不依赖 ffmpeg；原文件仍走 `/file` 下载）。
- **上传卡住修复与上传页重做（第一轮，后被上方「耗时日志专业化 & 上传跨页续传」取代）**：根因是小文件 XHR 与分片 fetch 均无超时，任一连接静默停滞就会让 worker 永久挂起、后续队列不再开始；修复：XHR 30s 停滞看门狗、单片 45s 超时（超时重新 init 对齐偏移续传）、chunk complete 5 分钟超时、哈希计算 45s 超时兜底；「继续添加」改为打开选择器前清空 `input.value`（避免 iOS Safari File 引用失效）；新增「重试失败项」（保留成功项、分片从服务端偏移续传）、reset / 旧轮次代号隔离、扫描未启动时不再空等；上传页按星轨 2.0 重做（原画质上传 eyebrow、玻璃拖放区 + 光晕图标 + 特性胶囊、待上传宫格卡片、进度环 + 渐变进度条 + 状态胶囊、完成页与失败列表、手机端适配）。
- **iPhone 多视频上传等待**：秒传预检查哈希收窄为「安全上下文（HTTPS / localhost）且 ≤24MB 用 WebCrypto」，局域网 HTTP 与更大文件不在主线程跑 JS 哈希，iOS 相册导出完成后立即开始上传（服务端完成时仍按内容判重）；选择器等待提示增加旋转指示与说明（iPhone 导出视频 / iCloud 原片需时间），兜底等待 60s → 180s。

## 变更要点（2026-12-17 及更早）

- **2026-12-19 部署模式 / 安全加固 / Docker**：`SHIGUANG_DEPLOY_MODE=public|intranet`、`SHIGUANG_BIND`、`SHIGUANG_TRUST_PROXY` + `client_ip.rs`、写接口同源校验、可选 `SHIGUANG_VIEWER_PASSWORD`（`Role::Viewer` + `/api/viewer/*` + 前端 `ViewerGate`）、`SHIGUANG_LOG_KEEP_DAYS`、优雅退出 + WAL checkpoint、缩略图解码上限 + 透明图白底、`Config::for_test`、Dockerfile / compose / Caddy / nginx 示例、`LEARNING.md` 与 `DEPLOYMENT.md`；集成测试 28 项。
- **2026-12-17 界面「星轨 Orbit」**：双主题 + 大字模式、新 Logo / PWA 图标、桌面顶栏与手机 4 Tab、Hero / 内容架 / 长按 ActionSheet / 多选批量操作 / 隐藏撤销、详情毛玻璃背景 + 侧栏 / 手机操作条、家庭双段、TV 全屏播放与玻璃控制栏、一起看、浅色液态毛玻璃与时段背景、后台旧版 macOS 风格；后端拆分 models / service / api/admin / repository.media / tests、写接口限流、登录锁定、代理失败冷却、配额预留、迁移 0009~0012、PRAGMA 调优、隐藏过滤统一等。
- 更早变更（0001~0008 迁移、扫描 / 上传 / 打标 / 帖子 / 备份 / 代理 / Live Photo 等）见 git 历史与 `LEARNING.md` 数据流章节。

## 下一步建议

1. 真机验收：iPhone Safari 相册多选 / 多视频导出等待（已修复 Safari XHR File.slice 响应问题，继续观察其他机型）/ 录像 / 全屏旋转 / Live Photo；Android / 电视 / 遥控器；TV 3840px 大图与 4K 视频代理真机复测（黑线 / 兼容性）；关闭 Windows 控制台窗口后日志出现「已退出」；桌面 Edge 竖屏视频黑屏复测（v4 4K 规格）。
2. 观测与延后项：watcher 事件级增量扫描（当前整目录遍历但已去逐文件查询）；CSS 层叠体系收敛（精确重复约 1.7KB，大扫除需独立评估视觉回归）；GET 级短期 SWR 缓存；更小尺寸响应式中图档位 / 视频预览预热；上传跨刷新 / 跨设备传输队列。
3. 细粒度上传限流与配额展示；相似照片更多维度（模糊 / 连拍）与批量整理操作；Windows 托盘图标 / 系统服务化；孤儿缓存清理巡检 / DB 体积展示。
4. 补充前端自动化 E2E（Playwright / Edge CDP 脚本固化）与更多交互 / 上传边界测试；用户明确暂不接 CI。

