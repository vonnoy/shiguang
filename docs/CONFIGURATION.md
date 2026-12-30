# 配置、接口与已知限制

> 配合 [`README.md`](../README.md)（项目概览与快速开始）与 [`DEPLOYMENT.md`](../DEPLOYMENT.md)（部署运维）使用。本文是完整的**环境变量表、API 摘要与已知限制**参考；所有变量也可在根目录 [`.env.example`](../.env.example) 查看带注释的样例。

## 1. 环境变量

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `SHIGUANG_MEDIA_DIR` | 当前目录 | 媒体目录（扫描范围） |
| `SHIGUANG_DATA_DIR` | `./data` | 数据库、`thumbs/`、`proxies/`、`live/`、`trash/`、`backups/`、`tls/`、`upload-sessions/`、`places.json` |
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
| `SHIGUANG_SLOW_STEP_MS` | `100` | 请求链路单步耗时（handler / service / repository）达到该毫秒数时以 warn 输出 `event=step.slow`（含 `step` / `duration_ms` / `duration_us` / `threshold_ms` / `request_id`）；0 = 不告警（`RUST_LOG=sg_timing=debug` 仍可看全部步骤 `event=step.completed`） |
| `SHIGUANG_SLOW_REQUEST_MS` | `500` | `/api/*` 请求总耗时达到该毫秒数时以 warn 输出 `event=http.request.slow`（含 `http_method` / `http_route` / `http_target` / `http_status` / `scheme` / `client_ip` / `duration_ms` / `threshold_ms` / `request_id`）；0 = 不告警 |
| `SHIGUANG_PROXY_MAX_GB` | `20` | 代理缓存上限（含 HEIC / 视频 / 大图显示代理），超限按最久未使用清理（0 = 不清理） |
| `SHIGUANG_BACKUP_HOURS` | `24` | 自动备份间隔小时（0 = 关闭） |
| `SHIGUANG_BACKUP_KEEP` | `7` | 自动备份保留份数（至少 1） |
| `SHIGUANG_TRASH_DAYS` | `30` | 回收站保留天数 |
| `SHIGUANG_LOG_FORMAT` | `text` | 日志格式：`text` 或 `json`。`text` 模式启动完成时在 stdout 打印 Rocket 风格启动横幅（ASCII 标题 + 运行环境 / 网络与协议 / 存储与外部工具 / 后台任务与功能 分组表；交互式终端带 ANSI 颜色，`NO_COLOR` / `TERM=dumb` / 非 TTY 自动输出纯文本）；`json` 模式不打印装饰文本，改为输出一条结构化「拾光已就绪」事件（字段含 version / git_sha / deploy_mode / http_url / https / http3 / cpu_cores / tokio_workers / pid / media_dir / data_dir / watcher / backup / startup_ms） |
| `SHIGUANG_LOG_FILE` | 空 | 按天滚动日志文件（如 `data/logs/shiguang.log`）；空 = 仅控制台。开启时启动横幅仍写 stdout，并额外在日志中记录一条「服务已就绪」 |
| `SHIGUANG_LOG_KEEP_DAYS` | `30` | 启动时清理早于该天数的滚动日志（0 = 不清理） |
| `SHIGUANG_CORS_ALLOW_ORIGIN` | 空 | 跨域前端源；空 = 同源。配置后允许带凭据跨域（`allow_credentials` + 显式请求头），前端需以 `VITE_API_BASE` 构建（请求使用 `credentials: 'include'`）；仍推荐同域反向代理 |
| `SHIGUANG_FFMPEG` / `SHIGUANG_FFPROBE` | 自动查找 `tools/ffmpeg/` | 工具路径 |
| `SHIGUANG_WEB_MODE` | `embed` | `embed` 内嵌前端；`static` 运行时读取磁盘 `web/dist` |
| `SHIGUANG_WEB_DIR` | `./web/dist`（static） | static 模式前端目录 |
| `SHIGUANG_HTTPS_PORT` | `8443` | HTTPS(TCP) + HTTP/3(UDP) 同端口；`0/off` 关闭 |
| `SHIGUANG_HTTP3` | `on` | HTTPS 端口同时开 UDP HTTP/3 |
| `SHIGUANG_TLS_CERT` / `SHIGUANG_TLS_KEY` | 空 | 自定义 PEM 证书 / 私钥（需同时设置）；空则自动生成自签证书到 `data/tls/` |
| `RUST_LOG` | `shiguang=info` | 日志级别（API 请求带 `X-Request-Id`；`sg_timing` 目标记录请求与步骤耗时，`=debug` 可看完整链路）。启动步骤的逐条日志（配置摘要、数据库完整性检查、数据目录 / 监听启动、扫描开始与结束、Live 配对、迁移前备份等）默认降为 `debug`，启动时 `info` 级别只看到启动横幅与告警 / 错误；`RUST_LOG=shiguang=debug` 可查看全部细节 |

## 2. API 摘要

所有 JSON 返回均为 `{ code, message, data }`（下表业务数据位于 `data`）。成功 `code = 0`；失败保留 HTTP 状态码且 `code` 为 5 位业务码（`40001` 参数、`40101` 口令、`40401` 不存在、`40901` 分片偏移冲突（重新 init 对齐续传）、`41601` Range、`42201` 不可处理、`42901` 限流、`50000` 内部、`50701` 容量不足），`data = null`。

- **浏览者**：`/api/health`、`/home`、`/feed`、`/media`、`/media/{id}`、`/media/{id}/neighbors|thumb|file|view|live`、`POST /api/media/{id}/prepare`（`?force=1` 忽略失败冷却）、`/collections*`、`/auto-collections*`、`POST /api/hide`、`POST /api/hide/restore`、`/archive`、`/search`、`/tv/playlist`、`/scan`（配置口令后需 admin/upload 会话）、`/posts/{id}`。
- **一起看（同步放映）**：`POST /api/watch/rooms`（创建房间，写接口按 IP 限流；返回 6 位房间码、控制密钥、片单快照与初始状态）→ `GET /api/watch/rooms/{code}`（公开状态与片单，不含控制密钥）→ WebSocket `GET /api/watch/rooms/{code}/ws`（升级前校验房间存在；`?key=` 携带控制密钥获得遥控权，否则只读跟看）。手机端页面 `/watch/{code}#k=控制密钥`（遥控器）或 `/watch/{code}`（跟看）。
- **上传**：`GET /api/upload/session`、`POST /api/upload/login|logout`；需要上传会话：`POST /api/upload`、`POST /api/upload/check`、`POST /api/upload/chunk/init`、`POST/DELETE /api/upload/chunk/{id}`、`POST /api/upload/chunk/{id}/complete`。
- **家庭互动**：`GET /api/interactions/{post|media}/{id}`、`POST /api/interactions/{post|media}/{id}/comments|reactions`、`GET /api/family/picks`、`POST /api/family/picks/{media_id}`、`GET /api/family/activity`。
- **后台**（登录 Cookie 或 `X-Admin-Password`）：`POST /api/admin/login|logout`、`GET /api/admin/session`、`/queue`、`/media/tags`、`/tags*`、`/auto-tag*`、`/places*`、`/collections/*`、`/posts*`、`/hidden*`、`/auto-collections*`、`/trash*`、`/health`、`/missing*`、`/duplicates`、`/similar`、`/media/trash`、`/missing/{id}/relocate`、`/backups*`（列表 / 创建 / 下载 / 删除 / 恢复 / 导入）、`DELETE /media/{id}`。完整路由见 `src/api/mod.rs`、`src/api/admin/`。

二进制接口 `/api/media/{id}/thumb|file|view|live` 与静态资源不包信封：`/view` 未就绪返回 `202` + 信封 `{"code":0,"message":"ok","data":{"status":"preparing","view_state":"pending"}}`，失败返回 `view_state:"failed"` + `error`。

**缩略图与缓存策略（矩阵）**

| 端点 | 内容 | Cache-Control | 条件请求 / 校验 |
| --- | --- | --- | --- |
| `GET /api/media/{id}/thumb` | 默认 480px JPEG 缩略图 | `private, max-age=86400` | ETag + `If-None-Match` → 304 |
| `GET /api/media/{id}/thumb?w=320\|640\|1280` | 响应式档位（懒生成 `data/thumbs/{id%256}/{id}@{w}.jpg`；其它值回落默认 480 档） | 同上，各档位 ETag 独立 | 同上 |
| `GET /api/media/{id}/file` / `view` / `live` | 原文件 / 显示代理 / 实况视频（支持单段 Range） | `private, max-age=86400` | ETag（len+mtime）；`If-None-Match` 304；`If-Range` 不匹配回 200；Range → 206 / 416 |
| 静态资源 `assets/*` | 带内容哈希的前端产物 | `public, max-age=31536000, immutable` | ETag / 304 |
| `index.html` 等其余静态文件 | SPA 入口 | `no-cache` | ETag / 304 |
| 备份下载、`/prepare` 的 202 响应等 | 不缓存内容 | `no-store` | — |

## 3. 已知限制与注意事项

- **真机与兼容**：真实 iPhone Safari 相册多选 / 原生相机录像 / 全屏旋转 / Live Photo 仍需真机复测；Android / 电视 / 遥控器 / Safari / Firefox 未测；iPhone Safari 上传前可能由系统转换 HEIC / 视频格式（服务端只保存收到的字节）。视频预览代理 v4 规格已提升至最高 3840×2160 H.264 High（level 自适应），旧 1080p 保守规格的桌面 Edge 竖屏黑屏问题需在更多真机复测（如复现查 `edge://media-internals`、硬件加速或 HDR）。
- **iPhone 相册多选视频**：iOS 会在系统层先导出 / 转码所选 HEIC 与视频（HEVC 视频、iCloud「优化存储」需先下载原片等），导出完成前 Safari 不会把文件交给页面，所以点「添加」后会等几秒甚至更久才开始上传，这是 iOS 相册 / Safari 的行为；上传页会显示等待提示（最长等待 180 秒）。想更快可在相册选择器右上角「选项 → 格式」选「当前」、减少单次选择数量或关闭 iCloud 优化存储。
- **媒体与代理**：代理首次播放需等待转码（详情 / 帖子 / 一起看显示进度）；`data/proxies` 默认 20GB 上限按最久未使用清理。HEIF EXIF / GPS、非标准 Motion Photo 未真机验证；视频位置仅解析十进制度 ISO6709。>3840px 照片统一以 3840px 显示代理呈现；需要转码的视频输出最高 3840×2160（4K UHD）H.264 High（level 自适应）/ 30fps MP4；≤3840 小图与 GIF 仍用原文件。代理规格升级后首次访问会自动重新生成（旧缓存自动清理）。
- **上传**：大文件按 4MB 分片续传，服务端支持幂等重传与 409 偏移冲突对齐；断点续传按 `文件名:大小:修改时间` 指纹匹配 24 小时内会话，未做跨设备传输队列 / 跨刷新持久化；总容量配额按数据库可见媒体大小统计（不含未扫描 / 回收站）；后台 / 上传会话保存在内存（重启后需重新登录）；明文 HTTP 下口令与 Cookie 为明文，建议 HTTPS；秒传预检查仅安全上下文（HTTPS / localhost）且 ≤24MB（WebCrypto），局域网 HTTP 或更大文件直接上传后由服务端按内容哈希判重复用（不占双份空间，但已消耗上传流量）。
- **搜索与整理**：FTS5 对少于 3 个字符的查询回退 LIKE；相似照片只覆盖照片 dHash，纯色 / 极简图可能误判相似；后台时间轴最多 1000 张；人脸识别未启用。
- **家庭与设备**：无账号体系，`X-Viewer-Id` 可被伪造；家庭互动 / 片单匿名共享；隐藏严格按设备。PWA 仅缓存静态外壳，离线时 API 不可用。
- **一起看（同步放映）**：房间与播放状态保存在进程内存（重启后失效，符合客厅临时放映定位）；空房间保留 10 分钟方便断线重连，最多 64 个房间、单房间 12 个连接；控制密钥只出现在创建响应与邀请链接 `#` 片段中，不写入服务器日志；视频同步以约 1 秒误差对齐时间线，弱网下可能触发追帧；无弹幕 / 聊天 / 投屏（Cast）协议。
- **对外部署（public）**：浏览端访问口令为可选（`SHIGUANG_VIEWER_PASSWORD`），未设置时同网段知道地址的人即可浏览照片（原图下载与 EXIF GPS 也在其中）；公网部署请设置访客口令并置于 HTTPS 反向代理之后（`SHIGUANG_TRUST_PROXY` 配好后 Secure Cookie / 真实 IP 限流 / HSTS 正常工作）；Docker 部署见 `DEPLOYMENT.md`。`image` 缩略图解码已限制宽高与内存上限（20k×20k / 256MB）并最多 4 路并发。
- **备份**：`.sgbackup` 不包含原照片 / 上传目录 / 缩略图 / 代理（需另行备份媒体目录）；归档为明文（含数据库与 TLS 私钥），请妥善保存；恢复时拒绝来自更新版本的备份（旧备份无版本字段仍兼容）。
- **天气**：仅 TV 右上角显示，默认请求浏览器定位与 api.open-meteo.com，可在「外观与显示 / 更多」关闭自动天气；离线或拒绝定位时回退手动 / 默认显示。
- **HTTPS / HTTP3**：默认自签证书需设备信任（或 `SHIGUANG_TLS_CERT/KEY` 换正式证书）；HTTP 8787 不自动跳转 HTTPS；UDP 端口需防火墙放行。
- **桌面集成**：Windows 托盘图标 / 系统服务未做（提供登录自启计划任务脚本 `tools/install-autostart.ps1`，需手动运行）；关闭控制台窗口会触发优雅退出并缩短后台等待，但系统强制结束进程时仍只能依赖 SQLite WAL 自身恢复。

## 4. 开发、测试与发布

```bash
# 前端（在 web/ 下）
npm run lint             # Biome：lint + 格式检查 + import 排序
npm run format           # 自动格式化（Biome 写回）
npm test                 # Vitest 单元 / 组件测试（16 个文件，jsdom 用于 Hook 测试）
npm run test:coverage    # 覆盖率报告（coverage/lcov.info）
npm run build            # tsc --noEmit + vite build
npm run e2e              # Playwright 冒烟 + 视觉回归 + 一起看同步（先在仓库根 cargo build 且上面 npm run build）
                         # 首次需要 npx playwright install chromium

# 后端（在仓库根）
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test               # 单元测试 + tests/api 集成测试
cargo run --release --example bench_queries -- 1000000 20  # 100 万条合成媒体的查询基准（10 万改 100000）
cargo audit              # 依赖漏洞审计（忽略项与原因见 .cargo/audit.toml）
```

- **CI**（`.github/workflows/ci.yml`）：`check`（ubuntu：前端 lint / test / coverage / build → Rust fmt / clippy / test → Playwright E2E → npm audit + cargo audit）、`windows`（Windows 专属代码路径的 clippy + test）、`msrv`（用 `1.100.1` 做 `cargo check --all-targets`）。
- **Release**（`.github/workflows/release.yml`）：推送 `v*` tag 自动构建 Windows / Linux / macOS（aarch64 + x86_64）压缩包并上传 GitHub Releases；tag 必须与 `Cargo.toml` 的 `version` 一致。
- **依赖更新**：`.github/dependabot.yml` 每周检查 Cargo / npm / GitHub Actions。
