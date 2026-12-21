# 拾光（shiguang）进度 & 续接提示

> 最后更新：2026-12-21。新 session 先读本文件与 `README.md`，再按需查看源码；功能清单、环境变量、API 摘要与已知限制以 `README.md` 为准，本文件只记录状态、约定、验证与变更要点。

## 当前状态

- **git 仓库已初始化**：`main` 为基线提交（`e3fef24`），优化改动在 `optimize/round1` 分支；`.gitignore` 忽略 `/data`、`/uploads`、`/tools/ffmpeg`、`/target`、`/target2`、`/web/dist`、`/web/node_modules`、`/web/data`、`/web/uploads`、`.env`、`/shiguang.exe`、`*.log`。未接远程仓库 / CI。
- 根目录 `shiguang.exe` 为最新 release 构建（`lto = "thin"` + `codegen-units = 1` + `strip`）；`web/dist` 为最新前端构建产物；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`npm test`、`npm run build` 全通过。
- **后端**：分层 `api → service → repository`，`models/` 按领域拆模块；`service` 下 scanner / upload / post / auto_tag / backup / proxy / live 与 `api/admin/`、`repository/media/`、`tests/api/` 均已模块化。SQLite WAL + 迁移 `0001~0012`（0012 为性能索引 + 互动孤儿清理触发器），启动 `quick_check`、迁移前快照、退出 `PRAGMA optimize`、单实例锁。安全、上传、备份、代理、搜索、互动、HTTP/3 等见 README。
- **前端**：React 19 + TS + Vite 8 + `lucide-react` + `motion`；`styles/orbit.css` 最后加载，承载「星轨 Orbit」双主题、液态毛玻璃（浅色更强高模糊 / 高饱和 / 通透白 + 高光描边）、时段感知渐变背景 + 胶片颗粒、Apple 浅色细节与各页面最终覆盖。`theme.tsx` 写入 `data-theme / data-theme-mode / data-text-size / data-daypart`。页面与组件拆分：`VideoPlayer`（hooks/impl/types）、`UploadPage`（transfer/sha256/useUploadQueue/UploadSections）、`MediaDetail`（usePhotoGestures/parts）、`TvPage`（tv/TvControls/useTvInput）、`Timeline`（layout/ArchivePanel）、`DisplaySettings`（Content 复用给移动端更多抽屉）、`components/ui/{Sheet,ActionSheet,Toast}`。
- **界面要点**：深空影院（dark）/ Apple 浅色（light）三态主题 + 大字模式；顶栏（桌面完整工具 + 4 档网格密度菜单，手机仅品牌 + 搜索 + 更多抽屉）；手机底部 4 等分 Tab；首页网络中英文语录 + Hero + 内容架；搜索命令面板 / 年月跳转浮层；详情当前图片毛玻璃背景 + 照片圆角与收小的边缘发光 + 桌面侧栏 / 手机操作条 + 移动端视频左右滑动切换；TV 全屏 contain、AnimatePresence 交叉过渡、悬浮自动隐藏毛玻璃控制栏；一起看同款影院风格；家庭页片单 + 动态；上传页 App 式暂存宫格；后台 macOS 系统设置风格（零模糊 / 动画）。

## 约定（不要改）

- 架构：`api`（不写 SQL）→ `service` → `repository`；新查询带 `visible_media_condition`（`deleted_at IS NULL AND live_companion_of IS NULL`）。
- 技术：Rust edition 2024 / 1.100.1；axum 0.8 显式 features；tokio full；React 19 + TS + Vite；依赖只用 USTC / npmmirror；无外部 CDN；无 Python；ffmpeg 在 `tools/ffmpeg/`。
- 界面：浏览者端不出现标签 / 整理概念；原文件不可改（上传原字节落盘；缩略图 `data/thumbs/`、代理 `data/proxies/`、实况 `data/live/`、回收站 `data/trash/`）。已发布迁移不可修改。
- 数据目录：`data/`、`uploads/` 是用户真实数据，**不要删**；`web/data`、`web/uploads` 为旧误启动备份（未确认归属，保留由用户手动处理）。
- 版本管理：小步提交，提交信息说明改了什么与为什么；`main` 保持可发布状态，功能 / 优化在分支上做、验证通过后合回 `main`。
- 构建 / 验证：结论必须实跑，未验证单列；临时文件放项目外（`%TEMP%`）并清理；前端改动先 `cd web && npm run build`；release 从项目根构建并复制根目录（占用时 `CARGO_TARGET_DIR=target2`，不杀用户进程）；每轮更新 `README.md` + `PROGRESS.md`（保持精简，不堆叠重复 changelog）。

## 验证记录

- **后端（2026-12-21）**：`cargo test` 85 单测 + 29 集成测试通过；`cargo clippy --all-targets -- -D warnings` 通过；`cargo fmt --check` 通过。
- **前端（2026-12-21）**：Vitest 6 个文件 20 项通过；`npm run build` 通过；主 chunk 已拆分为 `react` 257KB / `motion` 156KB / `index` ~96KB / `vendor` 64KB / `icons` 15KB（gzip 后分别约 82 / 55 / 27 / 20 / 5 KB）。
- **冒烟（2026-12-21，临时数据目录 + debug exe，端口 8799）**：`/` 协商 `br` / `gzip` 压缩并带 ETag，`If-None-Match` 返回 304；`/assets/react-*.js` 带 `immutable` 缓存；`/api/health` JSON 同样 gzip。
- **界面重构截图核对（2026-12-21，无头 Edge CDP + 临时数据副本，验证后已清理）**：年月跳转面板桌面 / 手机、深 / 浅主题、选中月份自动定位（年份轨道同步高亮）；管理后台深 / 浅主题 × 待整理 / 数据 / 帖子（含编辑）/ 合集 / 自动打标 / 时间轴 / 被隐藏 与登录页；TV 动画已还原（Ken Burns + 进出场缩放）；大图显示代理由集成测试 `oversized_photo_gets_bounded_display_proxy` 验证（3000×2000 → 代理 2560×1707 JPEG，原 /file 仍为 3000×2000）。真机电视复测仍需用户确认。
- **上传流程端到端（2026-12-21，无头 Edge CDP + 临时数据/媒体目录，验证后已清理）**：`DOM.setFileInputFiles` 选 5 张 jpg + 1 个 5MB mp4（走分片），待上传 6 项 → 上传中限速截图 → 完成页「已添加 6 个，其中 1 个重复已复用」，文件全部落到临时媒体目录；重复上传全部命中秒传 / 复用；深 / 浅主题 + 手机端截图核对。
- **后端（2026-12-17）**：`cargo test` 74 单测 + 23 集成测试通过；`cargo clippy --all-targets -- -D warnings` 通过；`cargo fmt --check` 通过。
- **前端（2026-12-17）**：Vitest 6 个文件 20 项通过（sha256 / 上传传输 / 天气开关 / 网格密度布局等）；`npm run build` 通过；`dist` 含 `manifest.webmanifest` / `sw.js` 且注入版本指纹。
- **无头 Edge CDP 验证**（临时数据副本 + `target/debug/shiguang.exe`，端口 8799 / 9223，验证后停止进程并清理 `%TEMP%`）：
  - 桌面 / 手机、深 / 浅主题：首页、搜索、年月跳转、详情（照片 / 视频 / 实况）、家庭、上传口令门、后台、TV、一起看、更多抽屉、网格密度菜单（1440px 下 10 / 8 / 6 / 5 列）；
  - TV：控制栏毛玻璃计算样式（`rgba(12,17,27,.44)` + `blur(30px) saturate(1.8)`）、浅色主题下保持深色高对比、图片 / 视频铺满视口、交叉过渡无全屏模糊滤镜；
  - 移动端：视频左右滑动切换（CDP 触摸事件 58 ↔ 57）、旧悬浮切换按钮已移除、顶栏仅保留靠右的搜索 + 更多；
  - 浅色液态毛玻璃与时段背景：`data-daypart`、背景渐变 / 颗粒计算样式与截图核对。
- **未验证 / 待真机**：真实 iPhone Safari 相册多选 / 录像 / 全屏旋转 / Live Photo；Android / 电视 / 遥控器 / Safari / Firefox；桌面 Edge 竖屏视频黑屏复测；HEIF EXIF/GPS 与非标准 Motion Photo；10 万级性能基准（用户明确排除）。

## 变更要点（2026-12-21 优化轮）

- **首屏交付**：`tower-http` 启用 br/gzip 压缩（文本 / JSON 自动压缩，图片视频自动跳过）；嵌入静态资源零拷贝 `&'static [u8]` + 内容 ETag/304 缓存（Static 模式按 mtime+size）；前端 Vite `codeSplitting` 拆分 react / motion / icons / vendor；`MediaCard` / `PostTile` / `HomeSections` memo 化、卡片操作菜单首次打开才挂载、年月归档首次打开面板时才请求；图片 `decoding="async"`。
- **后端热路径**：首页聚合独立查询 + 各年份「那年今日」并行；扫描开始一次载入 path → 媒体行索引；上传落盘时的 SHA-256 写入共享缓存，扫描入库直接复用（大小一致才采信）；`FfmpegClient` 全局并发预算（CPU 核数 1~4）；视频缩略图优先取第 1 秒（失败回退第 0 帧）。
- **可靠性与安全**：备份清单记录数据库迁移版本，恢复 / 启动应用时拒绝来自更新版本的备份（旧备份缺字段仍兼容）；CSP `connect-src` 收敛到同源 + 三个实际外部服务；CORS 启用 `allow_credentials` 并显式列头（前端跨域部署 `credentials: include`）；媒体支持 `If-Range`；运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint；Windows 控制台关闭 / 注销 / 关机触发优雅退出（缩短后台等待窗口）。
- **前端可访问性 / 工程**：新增 `useDialogFocus`（Sheet / 搜索浮层 / 年月面板焦点移入、Tab 循环、关闭还原）；路由级 `ErrorBoundary`；初始化 git 仓库并建立基线；release 配置加 `lto = "thin"`、`codegen-units = 1`、`strip = true`。

- **界面重做（同日）**：年月跳转面板重做为「年份轨道 + 月份密度热力」——4×3 月份格、底部密度条（年内归一化）、琥珀 / 蓝渐变高亮当前月、空月份幽灵卡、骨架屏 / 空态、回到最新、Portal 挂 body 修复手机 Tab 栏遮挡、打开定位当前年份；管理后台新增 `styles/admin.css`（最后加载）对齐星轨基调：深色深蓝底 + 琥珀强调、浅色白底 + 苹果蓝，侧栏 / 顶栏 / 卡片 / 按钮 / 分段控件 / 统计卡 4 列 / 横向二维码卡 / 登录页重做，修复浅色帖子列表深色头与合集编辑面板深色残留，后台仍禁用毛玻璃与关键帧动画。
- **搜索浮层毛玻璃重做**：与年月跳转面板同材质——深色深蓝玻璃 + 琥珀环境光晕 / 浅色通透白玻璃渐变 + 高光描边；搜索栏改为胶囊玻璃输入条（聚焦琥珀 / 蓝描边 + 柔和聚焦环），结果行、最近搜索胶囊、提示 / 空态图标块、底部键盘提示栏统一圆角与层级；Portal 挂 body 避免手机 Tab 栏遮挡，手机端为全屏毛玻璃搜索页。
- **TV 黑色网格 / 黑线修复（二次定位）**：首轮关闭大图缩放动画后仍复现 → 排除动画/transform 层原因，还原全部 TV 动画；改为解决更可能的根因「超大纹理被 GPU 拆块」：最长边 > 2560 的照片（GIF 除外）走显示代理生成 2560px JPEG（普通大图用 image crate 解码 + EXIF 方向转正，不依赖 ffmpeg；原文件仍走 `/file` 下载），避免电视 / 机顶盒 GPU（最大纹理常为 4096）对 4032×3024、3213×5712 等原图分块合成时出现瓦片黑线闪烁。

- **上传卡住修复与上传页重做（同日）**：根因是 XHR 小文件上传与分片 fetch 请求均无超时，任一连接静默停滞就会让 worker 永久挂起、后续队列不再开始；修复：XHR 30s 停滞看门狗、单片 45s 超时（超时重新 init 对齐偏移续传）、chunk complete 5 分钟超时、哈希计算超时兜底；>24MB 文件改用 `sha256FileHex` 流式哈希避免一次性读入内存；「继续添加」不在 onChange 里清空 input.value（避免 iOS Safari File 引用失效）；新增「重试失败项」（保留成功项、分片从服务端偏移续传）、reset/旧轮次代号隔离、扫描未启动时不再空等；上传页按星轨 2.0 重做（原画质上传 eyebrow、玻璃拖放区 + 光晕图标 + 特性胶囊、待上传宫格卡片、进度环 + 渐变进度条 + 状态胶囊、完成页与失败列表、手机端适配）。

- **iPhone 多视频上传等待优化**：非安全上下文（局域网 HTTP）与大文件（>24MB）不再跑主线程 JS 哈希做秒传预检查，iOS 导出完文件后立即开始上传；选择器等待提示增加旋转指示与更准确文案（说明 iPhone 导出视频 / iCloud 原片需要时间），兜底等待从 60s 延长到 180s。

## 变更要点（2026-12-17）

- **后端拆分与优化**：models / service / api/admin / repository.media / tests/api 模块化；新增写接口限流、按 IP+角色登录锁定、代理失败冷却与 `?force=1` 重试、配额预留、分片清理、备份哈希复核与 pre-* 仅留 5 份、扫描 UUID 头尾缓存、相似照片分桶、索引迁移 0012、PRAGMA 调优、隐藏过滤统一（含 `POST /api/hide/restore`、`GET /api/family/activity`）、`/api/scan` 权限收紧、`/api/health` 隐藏目录；前端 Vitest 与上传节流 / 取消 / PWA 版本指纹。
- **界面重构「星轨 Orbit」**：双主题 + 大字模式、新 Logo / PWA 图标、桌面顶栏与手机 4 Tab、Hero / 内容架 / 长按 ActionSheet / 多选批量操作 / 隐藏撤销、详情毛玻璃背景 + 侧栏 / 手机操作条、家庭双段、上传暂存宫格、后台 macOS 风格；删除全部天气背景（天气仅保留 TV 右上角）。
- **后续修复与打磨**：
  - 详情 / TV / 一起看：当前图片毛玻璃背景、照片圆角 + 小幅边缘发光（无 1px 亮边）、TV 去盒子全屏铺满 + 透明视频无黑边 + Ken Burns + AnimatePresence 过渡（去掉全屏模糊滤镜修复网格闪烁）、TV 玻璃控制栏与浅色下按钮可见、一起看全屏影院化、卡片悬停移除旧 tvOS 白描边。
  - 首页 / 工具：网络随机中英文语录、网格密度 4 档菜单（超紧凑 / 紧凑 / 舒适 / 宽松）、搜索命令面板、年月跳转浮层、上传页移动端宫格布局修复与 WebCrypto 秒传预检查恢复、移动端视频滑动切换（移除遮挡按钮与文字提示）、移动端顶栏精简为品牌 + 搜索 + 更多抽屉。
  - 视觉：深空渐变 + 时段感知配色 + 胶片颗粒背景（`?daypart=` 可预览）；Apple 浅色细节打磨（中性灰底、纯色蓝按钮、iOS 分段 / 开关绿、卡片 / 表单 / 家庭 / 上传 / 详情）；浅色液态毛玻璃增强（高模糊 / 高饱和 / 通透白 / 高光描边，覆盖玻璃类与顶栏 / Dock / 抽屉 / 弹层 / 详情面板按钮）；后台保持零模糊以保证速度。
- **2026-12-19 浅色详情顶栏**：浅色模式详情页（照片 / 视频预览）顶栏不再套用顶栏毛玻璃底（透明无模糊 / 无描边 / 无阴影），与深色一致只保留悬浮返回与操作按钮；普通顶栏仍保持浅色液态毛玻璃。
- **2026-12-19 部署模式切换**：新增 `SHIGUANG_DEPLOY_MODE=public|intranet`（默认 public）。intranet：后台/上传/触发扫描免口令、关闭 IP 限流、后台页显示「内网免密」且无退出登录；仍保留按设备隐藏过滤（匿名请求不算后台凭据）。public：强制 `SHIGUANG_ADMIN_PASSWORD` ≥8 位否则启动失败；两种模式均补充集成测试（25 项）。新增 `LEARNING.md` 项目学习路线与源码导读、`DEPLOYMENT.md` 部署运维手册（模式切换、反向代理示例、备份恢复 SOP、故障排查、上线安全检查、全面审阅清单见 `LEARNING.md` 第 8 节）。
- **2026-12-19 安全加固与 Docker**：`SHIGUANG_BIND`（public 默认 127.0.0.1 / intranet 0.0.0.0）；`SHIGUANG_TRUST_PROXY` + `src/client_ip.rs`（可信代理下 X-Forwarded-For 真实 IP、X-Forwarded-Proto 识别 HTTPS → Secure Cookie + HSTS）；写接口同源校验（Origin / Sec-Fetch-Site，跨站 403 / 40301）；可选浏览端口令 `SHIGUANG_VIEWER_PASSWORD`（Role::Viewer、`/api/viewer/session|login|logout`、前端 ViewerGate，admin/upload 独立）；`SHIGUANG_LOG_KEEP_DAYS` 旧日志清理；SIGTERM 优雅退出 + 退出时 `wal_checkpoint(TRUNCATE)`；缩略图解码宽高 20k / 内存 256MB 上限 + 4 路并发信号量、透明图合成白底；`Config::for_test`；Dockerfile / docker-compose.yml / docker-compose.caddy.yml / deploy/{Caddyfile,nginx.conf.example}（内置 ffmpeg，非 root）；修复队列测试受并发扫描 id 顺序影响的偶发失败。集成测试 28 项 + 新增单测。

## 下一步建议

1. 真机验收上传 / 播放 / Live Photo / 移动端手势与真实电视遥控器；复测桌面 Edge 竖屏视频黑屏；验证关闭控制台窗口后日志出现「已退出」。
2. 观测项（本轮未做）：watcher 事件触发的增量扫描（目前仍是全量遍历但已去掉逐文件查询）；CSS 层叠体系收敛（本轮只确认拼接产物精确重复仅约 1.7KB，大扫除需独立评估视觉回归）；GET 级短期 SWR 缓存；详情页中图档位 / 预览预热。
3. 上传跨设备传输队列 / 断点恢复、细粒度限流；相似照片更多维度（模糊 / 连拍）与批量整理操作；Windows 托盘图标 / 系统服务化。
4. 补充前端自动化 E2E（Playwright / Edge CDP 脚本固化）与更多交互 / 上传边界测试；用户明确暂不接 CI。

