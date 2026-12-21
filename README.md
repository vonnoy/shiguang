# 拾光（shiguang）

本地 / 局域网家庭回忆流：照片视频时间轴 + 整理后台 + 客厅 TV 模式 + 手机 / 电脑上传。单 `shiguang.exe` + SQLite（`data/shiguang.db`）+ 媒体文件夹即库。

- 后端：Rust edition 2024（1.100.1）+ axum 0.8 + sqlx SQLite + tokio。
- 前端：React 19 + TypeScript + Vite 8，`web/dist` 默认经 rust-embed 嵌入 exe；图标 `lucide-react`、动效 `motion`。
- 媒体工具：内置 `tools/ffmpeg/`（缩略图 / HEIC·HEVC 代理）。
- 进度、约定与续接提示见 [`PROGRESS.md`](PROGRESS.md)；**学习路线与源码导读见 [`LEARNING.md`](LEARNING.md)**；**部署模式、反向代理、备份恢复与故障排查见 [`DEPLOYMENT.md`](DEPLOYMENT.md)**。

## 快速开始

```bash
cd web && npm install && npm run build   # 前端构建到 web/dist
cd ..
cargo build --release                    # 必须在项目根执行
cp target/release/shiguang.exe ./shiguang.exe
./shiguang.exe
```

- 改前端样式时可设 `SHIGUANG_WEB_MODE=static`（或 `SHIGUANG_WEB_DIR`）从磁盘 `web/dist` 实时读取，只需 `npm run build`，无需重编译 Rust。
- 默认同时启动 HTTP（`8787`）与 HTTPS + HTTP/3（`8443`，自签证书在 `data/tls/`）；`SHIGUANG_HTTPS_PORT=0` 可关闭 TLS/H3。
- 访问 `http://127.0.0.1:8787/`；后台 `/admin` 口令在 `.env`（`SHIGUANG_ADMIN_PASSWORD`，public 模式必填 ≥8 位）；上传可单独设 `SHIGUANG_UPLOAD_PASSWORD`；浏览端可设 `SHIGUANG_VIEWER_PASSWORD` 开启访问口令。
- **Docker / Docker Desktop**：`docker compose up -d --build`（镜像多阶段构建，内置 Linux ffmpeg；`./photos` 挂载为媒体目录、`./data` 挂载为数据目录；公网 HTTPS 可叠加 `docker-compose.caddy.yml`）。完整步骤、反向代理与迁移说明见 [`DEPLOYMENT.md`](DEPLOYMENT.md)。
- 媒体目录默认 = 启动时当前目录；`data/`、`target/`、`web/` 自动跳过；误在 `web/` 启动会自动改用上级项目目录并读取上级 `.env`。
- 运行中的 exe 会锁文件：构建时用 `CARGO_TARGET_DIR=target2 cargo build --release` 再复制；**不要杀用户进程**。
- 约束：依赖只用 USTC cargo 镜像 / npmmirror；本机无 Python；无外部 CDN；临时验证目录放项目外并及时清理。

## 环境变量

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `SHIGUANG_MEDIA_DIR` | 当前目录 | 媒体目录（扫描范围） |
| `SHIGUANG_DATA_DIR` | `./data` | 数据库、`thumbs/`、`proxies/`、`live/`、`trash/`、`upload-sessions/`、`places.json` |
| `SHIGUANG_PORT` | `8787` | HTTP 端口（监听地址见 `SHIGUANG_BIND`） |
| `SHIGUANG_DEPLOY_MODE` | `public` | `public` 对外部署（强制 ≥8 位后台口令，口令 + IP 限流保护，默认只监听本机）；`intranet` 内网部署（后台 / 上传 / 触发扫描免口令、关闭 IP 限流、默认监听 `0.0.0.0`） |
| `SHIGUANG_BIND` | public→`127.0.0.1`，intranet→`0.0.0.0` | 监听 IP（如 `0.0.0.0` / `127.0.0.1` / 局域网 IP / `::`）；Docker 容器内固定为 `0.0.0.0` |
| `SHIGUANG_TRUST_PROXY` | 空 | 可信反向代理 IP / CIDR 列表（如 `127.0.0.1` 或 `172.16.0.0/12`）；仅对来自可信代理的请求采信 `X-Forwarded-For` / `X-Forwarded-Proto`（用于真实 IP 限流、Secure Cookie、HSTS） |
| `SHIGUANG_ADMIN_PASSWORD` | 空 | 后台口令（Cookie 会话 12 小时，兼容 `X-Admin-Password` 头）；public 模式必填 ≥8 位，否则拒绝启动 |
| `SHIGUANG_UPLOAD_PASSWORD` | 空 | 上传口令（未设回退后台口令；内网免口令）；Cookie 会话 12 小时 |
| `SHIGUANG_VIEWER_PASSWORD` | 空 | 可选：浏览端访问口令（仅 public 模式，≥8 位）；设置后时间轴/详情/原图/视频/互动需先输入访问口令（12h Cookie 会话），后台与上传不受影响；不设则浏览端开放 |
| `SHIGUANG_UPLOAD_CONCURRENCY` | `4` | 同时处理的上传请求上限（1~32） |
| `SHIGUANG_MIN_FREE_MB` | `512` | 上传 / 转码前要求保留的磁盘空闲空间（0 = 不检查） |
| `SHIGUANG_STORAGE_QUOTA_GB` | `0` | 媒体库总容量配额（GB，0 = 不限） |
| `SHIGUANG_UPLOAD_RATE_PER_MIN` | `300` | 单 IP 上传接口每分钟请求上限（0 = 不限） |
| `SHIGUANG_WRITE_RATE_PER_MIN` | `60` | 浏览者写接口（隐藏 / 评论 / 回应 / 片单）单 IP 每分钟上限（0 = 不限） |
| `SHIGUANG_PROXY_FAIL_COOLDOWN_SECS` | `300` | 显示代理生成失败后的冷却秒数（0 = 不冷却） |
| `SHIGUANG_PROXY_MAX_GB` | `20` | 代理缓存上限，超限按最久未使用清理（0 = 不清理） |
| `SHIGUANG_BACKUP_HOURS` | `24` | 自动备份间隔小时（0 = 关闭） |
| `SHIGUANG_BACKUP_KEEP` | `7` | 自动备份保留份数（至少 1） |
| `SHIGUANG_TRASH_DAYS` | `30` | 回收站保留天数 |
| `SHIGUANG_LOG_FORMAT` | `text` | 日志格式：`text` 或 `json` |
| `SHIGUANG_LOG_FILE` | 空 | 按天滚动日志文件（如 `data/logs/shiguang.log`）；空 = 仅控制台 |
| `SHIGUANG_LOG_KEEP_DAYS` | `30` | 启动时清理早于该天数的滚动日志（0 = 不清理） |
| `SHIGUANG_CORS_ALLOW_ORIGIN` | 空 | 跨域前端源；空 = 同源 |
| `SHIGUANG_FFMPEG` / `SHIGUANG_FFPROBE` | 自动查找 `tools/ffmpeg/` | 工具路径 |
| `SHIGUANG_WEB_MODE` | `embed` | `embed` 内嵌前端；`static` 运行时读取磁盘 `web/dist` |
| `SHIGUANG_WEB_DIR` | `./web/dist`（static） | static 模式前端目录 |
| `SHIGUANG_HTTPS_PORT` | `8443` | HTTPS(TCP) + HTTP/3(UDP) 同端口；`0/off` 关闭 |
| `SHIGUANG_HTTP3` | `on` | HTTPS 端口同时开 UDP HTTP/3 |
| `SHIGUANG_TLS_CERT` / `SHIGUANG_TLS_KEY` | 空 | 自定义 PEM 证书 / 私钥（需同时设置）；空则自动生成自签证书到 `data/tls/` |
| `RUST_LOG` | `shiguang=info` | 日志级别（API 请求带 `X-Request-Id`，写操作 INFO、查询 DEBUG） |

## 功能现状

### 界面（星轨 Orbit）

- **双主题**：深空影院（dark）/ Apple 系统浅色（light），跟随系统 + 三态切换持久化（`?theme=light|dark|system` 可预览）；大字模式；系统字体；`lucide-react` 功能图标（家庭回应 emoji 保留为内容）。
- **氛围背景**：纯 CSS 多层径向渐变 + 极淡 SVG 胶片颗粒（无动画、零请求），按本地时段切换四套配色（清晨 5–10 / 白天 10–17 / 黄昏 17–20 / 夜晚 20–5，`?daypart=morning|day|dusk|night` 可预览）；浅色模式为 Apple 中性底色 + 高模糊液态毛玻璃（顶栏、Dock、抽屉、弹层、详情按钮与面板）。
- **导航**：桌面顶栏 = 品牌 + 回忆 / 家庭 / 电视 + 跳转 / 搜索（`⌘K` 或 `/`）/ 网格密度 / 排序 / 外观 / 上传；手机顶栏 = 品牌 + 搜索 + 「更多」底部抽屉（跳转、2/3 列、排序、主题、大字、自动天气）；手机底部 4 等分 Tab（回忆 / 家庭 / 上传 / 电视）。
- **主页**：虚拟滚动混合流（媒体 + 帖子）、大标题与网络随机文艺语录（中英文，带本地兜底）、Hero「一起看 / 查看这张」、今天更多 / 合集 / 自动整理 / 那年今日内容架；桌面网格密度四档（超紧凑 / 紧凑 / 舒适 / 宽松，选择菜单带预览）、手机 3 / 2 列切换；下拉刷新、新入库提示、多选批量加入片单 / 下载 / 隐藏（可撤销）。
- **搜索与年月跳转**：毛玻璃命令面板（分组结果、缩略图、计数胶囊、最近搜索、移动端全屏）与年份卡片式月历浮层（带图标标题、计数、悬停 / 选中反馈）。
- **媒体详情**：当前图片重度模糊背景；预览时顶栏不显示底栏（浅色同深色，只保留悬浮返回与操作按钮）；照片圆角 + 柔和边缘发光 + 桌面悬停上浮；桌面右侧可开合「信息 / 互动」侧栏，手机底部悬浮操作条（下载原图 / 互动 / 放大 / 实况）；照片双击放大平移、左右滑动切换、轻点沉浸；移动端视频左右滑动切换（跟手位移 + 两侧方向提示，避开播放器控制条，无悬浮按钮遮挡）；长按 / 右键 ActionSheet。
- **TV `/tv`**：当前图片毛玻璃背景、全屏 contain 铺满、Ken Burns 缓慢放大、AnimatePresence 交叉过渡、悬浮自动隐藏毛玻璃控制条、右上角时钟 + 实时天气 / 温度（Open-Meteo，默认自动定位，可在显示设置关闭）、遥控器方向键焦点导航。
- **一起看**：全屏影院风格，当前画面毛玻璃背景 + TV 同款玻璃控制栏 + 交叉过渡 + 底部细进度条，按分辨率完整适配。
- **家庭页**：家庭片单 + 家庭动态（最近评论 / 回应 / 加入片单，后端 `GET /api/family/activity`）。
- **上传页**：口令门、App 式待上传宫格（预览 / 移除 / 继续添加）、底部提交按钮、最小化为页内进度卡片；拖拽 / 文件夹 / 手机拍照录像；进度与完成页统一主题。
- **后台 `/admin`**：macOS 系统设置风格（侧栏 + 分组卡片、零毛玻璃 / 动画优化），口令登录；待整理、自动打标（GPS 地点 + 同天同地点事件、标签合并、候选地点）、时间轴圈图、帖子、合集标签、被隐藏、自动合集、数据（健康、缺失重定位、回收站、重复内容、相似照片、备份恢复、二维码、磁盘剩余）、上传、电视入口。
- **搜索浮层**：星轨毛玻璃面板（深色深蓝玻璃 + 琥珀光晕 / 浅色通透白玻璃渐变），胶囊玻璃搜索栏带聚焦描边，结果 / 最近搜索 / 提示 / 空态统一圆角层级，底部键盘提示；手机端全屏毛玻璃搜索页（Portal 挂 body，不被底部 Tab 栏遮挡）。
- **年月跳转 / 管理后台**：年月跳转浮层为年份轨道 + 每月密度条热力格（当前月渐变高亮、空月幽灵卡、骨架屏 / 空态、回到最新）；管理后台与主站共用 Orbit 语义色（深色深蓝底 + 琥珀强调 / 浅色白底 + 苹果蓝），卡片 16px 圆角 + 柔和投影、分段维度控件、统计卡网格、紧凑二维码卡与重新设计的登录页，仍保持无毛玻璃 / 无关键帧动画的性能策略。
- **PWA**：`manifest.webmanifest` + `sw.js`（Vite 构建注入版本指纹；导航 / 清单网络优先并清理旧缓存；静态外壳离线缓存，API / 媒体不缓存）；重绘「星轨光圈 × 星芒」Logo 与全套图标。

### 后端与媒体

- **原文件与预览分离**：原文件不可改（上传原字节落盘为 UUIDv7 + 原扩展名）；缩略图 `data/thumbs/`、代理 `data/proxies/`、实况 `data/live/`、回收站 `data/trash/`。HEIC / HEIF 与最长边 > 2560 的大图代理 JPEG 最长边 2560（<= 2560 的小图直接返回原图，GIF 保持原样；大图代理用 image crate 解码并应用 EXIF 方向，原文件仍可通过 `/file` 下载）；视频代理 v3：H.264 Main@4.0、30fps、≤1920×1080（`proxies/{id%256}/{id}.v3.mp4`，`&pv=3`）。
- **扫描 / 媒体**：3 路有限并发扫描、跳过 `data/`/`web/`/隐藏/依赖目录；扫描开始一次载入 path → 媒体行索引；内容 SHA-256 + 照片 dHash（由缩略图计算），刚上传的文件直接复用上传时算好的 SHA-256（不重复整读）；缩略图缺失按需生成 + singleflight，视频缩略图优先取第 1 秒（失败回退第 0 帧）；`thumb/file/view/live` 支持 ETag / 304、`If-Range` + `private, max-age=86400`；代理并发 2、`-progress` 百分比、磁盘检查、失败冷却（`?force=1` 重试）、LRU 缓存上限；ffmpeg / ffprobe 全局并发预算（按 CPU 核数 1~4）；Live Photo（iOS 同名 / UUID 配对 + Android Motion Photo 提取）。
- **上传**：multipart 流式写盘（.part → UUIDv7）、扩展名与魔数校验、4GB/文件、并发槽位、磁盘余量、单 IP 限流、总容量配额（预留防并发超卖）；前端 XHR 30s 停滞看门狗与单片 45s 超时（超时自动重新 init 对齐偏移续传，不再无限卡住），完成后可「重试失败项」（保留已成功项、分片续传）；安全上下文（HTTPS / localhost）≤24MB 用 WebCrypto 做秒传预检查（其余直接上传，不在主线程跑 JS 哈希，服务端完成时仍按内容判重）；>4MB 分片上传（8MB/片、会话持久化、同指纹续传、单片重试、取消清理）；重复内容服务端复用已有文件。iOS 兼容（原生事件、透明 input、轮询兜底、录像不强制低清 capture）。（`.part` → UUIDv7）、扩展名与魔数校验、4GB/文件、并发槽位、磁盘余量、单 IP 限流、总容量配额（预留防并发超卖）；安全上下文（HTTPS / localhost）≤128MB 走 `/api/upload/check` 秒传预检查；>4MB 分片上传（8MB/片、会话持久化、同指纹续传、单片重试、取消清理）；重复内容服务端复用已有文件。iOS 兼容（原生事件、透明 input、轮询兜底、录像不强制低清 capture）。
- **搜索**：FTS5 trigram（≥3 字符），短词回退 LIKE。
- **备份与恢复**：`.sgbackup` 归档（SQLite `VACUUM INTO` 快照 + data 根文件 + `tls/` + `trash/`，SHA-256 清单 + 数据库迁移版本）；定时备份、保留份数；后台创建 / 列表 / 下载 / 删除 / 恢复 / 导入；恢复暂存 `data/restore-pending/`，下次启动前替换并保留 pre-restore 副本；恢复时拒绝来自更新版本的备份（旧备份无版本字段仍兼容）；`pre-*` 快照只保留最近 5 份。
- **相似照片 / 缺失**：后台重复内容分组与相似照片分组（dHash 汉明距离 ≤6）批量移入回收站；缺失文件扫描时按内容哈希自动重定位保原 id，或后台上传替换手动重定位。
- **家庭互动**：评论、表情回应（按设备切换）、家庭片单；写接口按 IP 限流；隐藏媒体统一过滤（列表 / 详情 / 相邻 / 帖子 / 互动 / 片单 / 直链，后台会话可预览）；`POST /api/hide/restore` 撤销隐藏。
- **部署模式**：`SHIGUANG_DEPLOY_MODE=public|intranet`（`.env` 修改后重启生效）。`public`（默认）对外部署：未配置 ≥8 位后台口令拒绝启动，后台与上传独立口令 + 12h 内存会话 Cookie（HttpOnly / SameSite=Lax / HTTPS 自动 Secure）、恒定时间比较、按 IP + 角色连续 5 次失败锁 60s、上传/写接口 IP 限流，默认只监听 `127.0.0.1`；可选 `SHIGUANG_VIEWER_PASSWORD` 开启浏览端访问口令（`/api/viewer/session|login|logout`，前端 `ViewerGate` 弹窗，后台 / 上传不受影响）；`intranet` 内网部署：后台、上传、触发扫描全部免口令，关闭 IP 限流，默认监听 `0.0.0.0`（`/api/admin/session` 返回 `open: true`，后台隐藏登录/退出），「不再显示这张」仍按设备生效（匿名请求不视作后台预览）。两种模式均：写接口同源校验（`Origin` / `Sec-Fetch-Site` 拒绝跨站写请求，防 CSRF）、可信反向代理头（`SHIGUANG_TRUST_PROXY` 下采信 `X-Forwarded-For` / `X-Forwarded-Proto`，HTTPS 响应带 HSTS）、安全响应头（nosniff / Referrer-Policy / X-Frame-Options / Permissions-Policy / CSP）。
- **HTTP/3**：`src/tls.rs` 自签证书（主机名 / 出口 IP 变化自动重签）+ `SHIGUANG_TLS_CERT/KEY`；`src/http3.rs` h3 + quinn + rustls(ring)，同端口 TCP HTTPS + UDP HTTP/3（BBR、并发流 64/16、`max_incoming=256`、退出 CONNECTION_CLOSE），Alt-Svc。
- **运维**：`tracing-appender` 按天滚动日志、JSON 日志、`X-Request-Id`；`/api/health`（目录路径仅 admin）；启动 `quick_check`、迁移前快照、运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint、退出 `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`（SIGTERM / Ctrl+C / Windows 关闭控制台·注销·关机均走优雅退出）、单实例文件锁、SQLite WAL + 性能 PRAGMA；`tools/check.ps1` 一键检查；`tools/install-autostart.ps1` 登录自启计划任务（需手动运行）。
- **静态资源交付**：嵌入资源零拷贝 + 基于内容的 ETag/304（Static 模式按 mtime+size）；HTML / JS / CSS / JSON 按 `Accept-Encoding` 自动 br / gzip 压缩；前端按 `react` / `motion` / `icons` / `vendor` 拆 chunk 便于长效缓存；`MediaCard` / `PostTile` / `HomeSections` memo 化，卡片操作菜单首次打开才挂载；年月归档数据在面板首次打开时才请求；首页聚合查询并行执行。
- **电视模式**：`/tv` 全屏轮播（那年今日 / 精选 / 合集混合或单一来源）；照片缓慢缩放（Ken Burns，大图经 2560px 显示代理避免电视 GPU 超大纹理拆块产生黑线闪烁），视频播完或 60 秒自动翻页，遥控键位 ←→ 切换、空格暂停、1-4 切来源、M 静音、F 全屏、Esc 退出。
- **视频播放器**：自研 `VideoPlayer`（详情 / 帖子 / 一起看 / TV 共用）：自绘控制条（进度悬停预览与拖动、倍速、音量、画中画、全屏横屏）、缓冲动画、加载 / 失败重试卡片、键盘快捷键（空格 / K、←→ 5s、↑↓ 音量、M 静音、F 全屏、P 画中画）、移动端单击显隐 / 双击快退快进 10s。
- **返回保留位置**：时间轴 / 合集 / 自动合集 / 帖子 / 家庭片单按浏览器历史条目保存滚动位置；虚拟时间轴目标超出首屏加载范围时自动续拉分页后定位。
- **缓存 / 设备**：媒体 URL 带 `?v={created_at}-{mtime}-{file_size}`；JSON API `no-store`；无账号，`X-Viewer-Id` 仅用于设备隐藏与家庭身份。前端路由懒加载、GET 并发去重、列表切换取消、`ErrorBoundary`、请求超时 / Abort、首页轮询隐藏暂停 + 指数退避。

## 架构约定

- **后端分层**：`api`（路由 / handler + 统一信封，不写 SQL）→ `service`（`XxxService` struct 持有依赖）→ `repository`（`XxxRepository` struct 持有 `SqlitePool`）；启动装配在 `src/state.rs::Services::new`。所有 ffmpeg / ffprobe 调用集中在 `src/client/ffmpeg.rs::FfmpegClient`。
- **统一返回信封**：所有 JSON 接口返回 `{ code, message, data }`。成功 `code = 0` / `message = "ok"`；失败保留 HTTP 状态码且 `code` 为 5 位业务码（`40001` 参数、`40101` 口令、`40401` 不存在、`41601` Range、`42201` 不可处理、`42901` 限流、`50000` 内部、`50701` 容量不足），`data = null`。定义见 `src/api/response.rs`、`src/error.rs`。
- **二进制不包信封**：`/api/media/{id}/thumb|file|view|live` 与静态资源直接返回字节；`/view` 未就绪返回 202 + 信封 `{"code":0,"message":"ok","data":{"status":"preparing","view_state":"pending"}}`，失败返回 `view_state:"failed"` + `error`。
- **错误处理**：`thiserror` 定义 `AppError`（HTTP 状态 + 业务码）与 `FfmpegError` / `ThumbnailError`；`anyhow + context` 用于启动与后台任务日志流程。
- **前端 API 层**：`web/src/api/client.ts` 统一 `fetch`、拆信封、抛 `ApiError(status, code, message)`；业务对象 `mediaApi / homeApi / feedApi / collectionApi / postApi / discoverApi / uploadApi / interactionApi / adminApi`；类型在 `web/src/api/types/`；页面不出现原始 `/api/...` 路径（`apiUrl()` 拼媒体地址除外）。
- **前端样式加载顺序**：`styles/tokens.css → base.css → features.css → theme.css → styles-appletv.css → styles-weather.css → styles-apple.css → components.css → styles/orbit.css`（`orbit.css` 最后加载，承担 Orbit 主题、组件、页面与最终覆盖；各节编号注释可定位）。主题 / 时段状态由 `theme.tsx` 写入 `<html data-theme data-theme-mode data-text-size data-daypart>`。
- **数据目录**：`data/`、`uploads/` 是用户真实数据，**不要删**；`web/data`、`web/uploads` 为旧误启动备份（未确认归属，由用户手动处理）。

## 目录结构

```
src/api/          路由与 handler + response.rs 统一响应信封（不写 SQL）；admin/ 子模块
src/service/      业务层 XxxService（scanner/upload/post/auto_tag/backup/proxy/live/... 子目录模块）
src/repository/   数据层 XxxRepository（所有 SQL）；media/ 子模块
src/client/       外部工具客户端（ffmpeg.rs：FfmpegClient 封装 ffmpeg/ffprobe）
src/models/       领域模型模块（media/post/collection/home/maintenance/upload/interaction）
src/              config.rs state.rs router.rs stream.rs error.rs http3.rs tls.rs main.rs
migrations/       0001 … 0012_perf_indexes.sql（不可修改已有迁移）
tests/api/        main.rs + 集成测试子模块（common/media/admin/posts/hidden/auto_tag/proxies/uploads/data/interactions）
web/src/api/      client.ts + 领域 API 对象 + types/
web/src/          React 前端（pages/、components/、components/ui/、styles/、theme.tsx、weather.ts）
web/public/       manifest.webmanifest、sw.js、favicon / PWA 图标
data/             shiguang.db、thumbs/、proxies/、live/、trash/、backups/、places.json
uploads/          上传原文件
tools/ffmpeg/     ffmpeg.exe / ffprobe.exe
```

## API 摘要

所有 JSON 返回均为 `{ code, message, data }`（下表业务数据位于 `data`）。

- **浏览者**：`/api/health`、`/home`、`/feed`、`/media`、`/media/{id}`、`/media/{id}/neighbors|thumb|file|view|live`、`POST /api/media/{id}/prepare`（`?force=1` 忽略失败冷却）、`/collections*`、`/auto-collections*`、`POST /api/hide`、`POST /api/hide/restore`、`/archive`、`/search`、`/tv/playlist`、`/scan`（配置口令后需 admin/upload 会话）、`/posts/{id}`。
- **上传**：`GET /api/upload/session`、`POST /api/upload/login|logout`；需要上传会话：`POST /api/upload`、`POST /api/upload/check`、`POST /api/upload/chunk/init`、`POST/DELETE /api/upload/chunk/{id}`、`POST /api/upload/chunk/{id}/complete`。
- **家庭互动**：`GET /api/interactions/{post|media}/{id}`、`POST /api/interactions/{post|media}/{id}/comments|reactions`、`GET /api/family/picks`、`POST /api/family/picks/{media_id}`、`GET /api/family/activity`。
- **后台**（登录 Cookie 或 `X-Admin-Password`）：`POST /api/admin/login|logout`、`GET /api/admin/session`、`/queue`、`/media/tags`、`/tags*`、`/auto-tag*`、`/places*`、`/collections/*`、`/posts*`、`/hidden*`、`/auto-collections*`、`/trash*`、`/health`、`/missing*`、`/duplicates`、`/similar`、`/media/trash`、`/missing/{id}/relocate`、`/backups*`（列表 / 创建 / 下载 / 删除 / 恢复 / 导入）、`DELETE /media/{id}`。完整路由见 `src/api/mod.rs`、`src/api/admin/`。

## 测试与验证

```bash
cargo test                            # 85 单测 + 29 集成测试
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cd web && npm test && npm run build   # Vitest 20 项（6 个文件）+ tsc + Vite
# 或一键：powershell -File tools/check.ps1
```

- 无头 Edge（`C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`）CDP 验证：桌面 / 手机、深 / 浅主题、首页 / 搜索 / 年月跳转 / 详情 / 家庭 / 上传口令 / 后台 / TV / 一起看 / 更多抽屉 / 网格密度菜单 / 时段背景 / 液态毛玻璃；临时数据副本放 `%TEMP%` 并在验证后停止进程与清理目录。
- 已验证要点：v3 代理 608×1080 Main@4.0/30fps、原文件与 `/file` 下载 SHA-256 一致、iOS UA 上传、图片双击 / 单击放大、Android Motion Photo 提取 + iOS UUID 配对、`web/` 启动回退上级目录、强制 QUIC `/api/health`、恢复 / 备份 / 代理冷却 / 分片续传 / 互动 / 相似照片 / 缺失重定位测试。

## 已知限制

- **真机与兼容**：真实 iPhone Safari 相册多选 / 原生相机录像 / 全屏旋转 / Live Photo 仍需真机复测；Android / 电视 / 遥控器 / Safari / Firefox 未测；iPhone Safari 上传前可能转换 HEIC / 视频格式（服务端只保存收到的字节）。桌面 Edge 竖屏视频黑屏有声音问题按 v3 保守规格待复测（如复现查 `edge://media-internals`、硬件加速或 HDR）。
- **媒体与代理**：代理首次播放需等待转码（详情 / 帖子 / 一起看显示进度）；`data/proxies` 默认 20GB 上限按最久未使用清理。HEIF EXIF / GPS、非标准 Motion Photo 未真机验证；视频位置仅解析十进制度 ISO6709。
- **iPhone 相册多选视频**：iOS 会在系统层先导出 / 转码所选 HEIC 与视频（HEVC 视频、iCloud「优化存储」需先下载原片等），导出完成前 Safari 不会把文件交给页面，所以点「添加」后会等几秒甚至更久才开始上传，这是 iOS 相册 / Safari 的行为；上传页会显示等待提示（最长等待 180 秒）。想更快可在相册选择器右上角「选项 → 格式」选「当前」、减少单次选择数量或关闭 iCloud 优化存储。
- **上传**：断点续传按 `文件名:大小:修改时间` 指纹匹配 24 小时内会话，未做跨设备传输队列与总请求体上限；总容量配额按数据库可见媒体大小统计（不含未扫描 / 回收站）；后台 / 上传会话保存在内存（重启后需重新登录）；明文 HTTP 下口令与 Cookie 为明文，建议 HTTPS；真秒传预检查依赖安全上下文且 ≤128MB，HTTP 局域网或大文件上传后由服务端判重复用已有文件（不占双份空间，但已消耗上传流量）。
- **搜索与整理**：FTS5 对少于 3 个字符的查询回退 LIKE；相似照片只覆盖照片 dHash，纯色 / 极简图可能误判相似；后台时间轴最多 1000 张；人脸识别未启用。
- **家庭与设备**：无账号体系，`X-Viewer-Id` 可被伪造；家庭互动 / 片单匿名共享；隐藏严格按设备。PWA 仅缓存静态外壳，离线时 API 不可用。
- **对外部署（public）**：浏览端访问口令为可选（`SHIGUANG_VIEWER_PASSWORD`），未设置时同网段知道地址的人即可浏览照片（原图下载与 EXIF GPS 也在其中）；公网部署请设置访客口令并置于 HTTPS 反向代理之后（`SHIGUANG_TRUST_PROXY` 配好后 Secure Cookie / 真实 IP 限流 / HSTS 正常工作）；Docker 部署见 `DEPLOYMENT.md`。`image` 缩略图解码已限制宽高与内存上限（20k×20k / 256MB）并最多 4 路并发。
- **备份**：`.sgbackup` 不包含原照片 / 上传目录 / 缩略图 / 代理（需另行备份媒体目录）。
- **天气**：仅 TV 右上角显示，默认请求浏览器定位与 api.open-meteo.com，可在「外观与显示 / 更多」关闭自动天气；离线或拒绝定位时回退手动 / 默认显示。
- **HTTPS / HTTP3**：默认自签证书需设备信任（或 `SHIGUANG_TLS_CERT/KEY` 换正式证书）；HTTP 8787 不自动跳转 HTTPS；UDP 端口需防火墙放行。
- **桌面集成**：Windows 托盘图标 / 系统服务未做（提供登录自启计划任务脚本 `tools/install-autostart.ps1`，需手动运行）；关闭控制台窗口会触发优雅退出并缩短后台等待，但系统强制结束进程时仍只能依赖 SQLite WAL 自身恢复。

## Roadmap（后续）

- 真机验收上传 / 播放 / Live Photo / 移动端手势与真实电视遥控器；复测桌面 Edge 竖屏视频。
- 上传跨设备传输队列 / 进度恢复；细粒度限流；相似照片更多维度（模糊 / 连拍）与整理操作。
- Windows 托盘图标 / 系统服务化；PWA 离线 API 缓存策略增强；视频卡片静音预览。
- 前端自动化 E2E（Playwright / Edge CDP 脚本固化）与更多交互 / 上传边界测试；后台视觉继续收敛。
