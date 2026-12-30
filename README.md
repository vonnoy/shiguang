<p align="center">
  <img src="web/public/icon-192.png" width="112" height="112" alt="拾光 shiguang" />
</p>

<h1 align="center">拾光 · shiguang</h1>

<p align="center">
  本地优先的家庭回忆流：照片视频时间轴、整理后台、客厅 TV 模式与多端上传，<br/>
  一个可执行文件 + SQLite + 你的媒体文件夹，就能长期运行在家里。
</p>

<p align="center">
  <a href="https://github.com/vonnoy/shiguang/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/vonnoy/shiguang/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-green.svg" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-000?logo=rust&logoColor=white" />
  <img alt="React" src="https://img.shields.io/badge/React-19-149ECA?logo=react&logoColor=white" />
  <img alt="SQLite" src="https://img.shields.io/badge/SQLite-WAL-003B57?logo=sqlite&logoColor=white" />
  <img alt="Docker" src="https://img.shields.io/badge/Docker-ready-2496ED?logo=docker&logoColor=white" />
</p>

## ✨ 这是什么

**拾光**是一个自托管的家庭相册 / 回忆流服务，为「放在家里 NAS / 旧电脑上，全家人一起看照片」而设计：

- **本地优先**：媒体文件保留原始字节、不做压缩、不改原件；数据库与全部派生文件都在本地 `data/` 目录。
- **单二进制**：Rust 后端 + 编译进可执行文件的 React 前端，拷一个 `shiguang.exe`（或 Docker 镜像）即可运行。
- **为家庭场景打磨**：手机 / 电脑 / 电视都能用；暗色「深空影院」与浅色「晨光画廊」双主题；客厅 TV 轮播与浮层停留、时光回溯。

## 🖼️ 界面预览

| 回忆流（深空影院） | 回忆流（晨光画廊） |
| --- | --- |
| ![回忆流深色](docs/screenshots/timeline-dark.png) | ![回忆流浅色](docs/screenshots/timeline-light.png) |
| 媒体详情 | 客厅 TV 模式 |
| ![媒体详情](docs/screenshots/media-detail.png) | ![客厅 TV 模式](docs/screenshots/tv.png) |
| 上传 | 整理后台 |
| ![上传](docs/screenshots/upload.png) | ![整理后台](docs/screenshots/admin.png) |

> 截图使用程序生成的合成演示素材（非真实照片），数据位于临时目录。

## 📸 主要功能

- **回忆流**：虚拟滚动的照片 / 视频混合时间轴，首页聚合「今天 / 最近」「那年今日」「新入库」、合集与自动整理；年月跳转浮层（年份轨道 + 月份密度热力格）。
- **搜索**：FTS5 全文搜索合集、自动整理与帖子；毛玻璃命令面板（`⌘K` / `/` 唤起）。
- **媒体详情**：沉浸式查看、手势缩放 / 滑动切换、视频自研播放器（进度预览、倍速、画中画 / 全屏、快捷键）、Live Photo（iOS 配对 + Android Motion Photo）。
- **客厅 TV `/tv`**：全屏轮播、Ken Burns 缓慢缩放、交叉过渡、时钟与天气、遥控器方向键导航。
- **一起看（同步放映）**：电视点「一起看」生成 6 位房间码 + 二维码；手机扫码（链接 `#k=` 携带控制密钥）成为遥控器——上一张 / 下一张 / 暂停 / 选片 / 视频 ±10 秒；其它设备打开 `/watch/{房间码}` 只能跟看。房间状态由服务端时间线驱动（照片 8 秒自动翻页、视频按 `duration_ms`），晚加入从中途接入，多端实时同步。
- **上传 `/upload`**：拖拽 / 文件夹 / 手机相册与拍照录像；大文件分片续传、秒传与重复内容复用、失败项一键重试；按原文件保存。上传队列挂在路由之上，切到其他页面仍会继续上传（全局悬浮进度胶囊可随时返回），只有主动取消 / 重置才会清理服务端分片会话。
- **整理后台 `/admin`**：待整理队列、自动打标（EXIF GPS 地点 + 同日同地点事件）、标签 / 合集、帖子、自动合集、被隐藏、数据健康 / 回收站 / 重复与相似照片 / 备份恢复、手机访问二维码。
- **家庭互动**：评论、表情回应、家庭片单与家庭动态。
- **媒体管线**：incremental 扫描与文件监听；缩略图；HEIC / HEIF、非兼容视频与超大照片的按需显示代理（3840px JPEG / 4K H.264 MP4）；EXIF 方向与拍摄时间。
- **安全与运维**：`public` / `intranet` 双部署模式、后台 / 上传 / 访客独立口令、可信反向代理、HTTPS + HTTP/3、本地 `.sgbackup` 备份与版本校验、请求链路耗时追踪。

## 🧱 技术栈

| 层 | 选型 |
| --- | --- |
| 后端 | Rust（edition 2024）+ axum 0.8 + tokio + sqlx（SQLite WAL） |
| 前端 | React 19 + TypeScript + Vite 8 + motion + lucide-react，自研 CSS 设计系统（无 UI 组件库） |
| 媒体 | `image` / `kamadak-exif` / `ffmpeg`（ffprobe + 按需转码） |
| 部署 | 单 exe（rust-embed 内嵌前端）或 Docker / Compose（可叠加 Caddy），可选 Nginx |

## 🚀 快速开始

### 下载预编译版本（推荐）

推送到 `v*` tag 时 CI 会自动构建全平台压缩包并上传到 [GitHub Releases](https://github.com/vonnoy/shiguang/releases)：Windows x64、Linux x64、macOS Apple Silicon、macOS Intel。解压后按 `.env.example` 配置即可运行（压缩包不含 ffmpeg：视频缩略图 / 转码需要另行准备 `ffmpeg` / `ffprobe`）。

### 本地运行

准备：Rust ≥ 1.100.1、Node.js 20+（CI 使用 Node 24）；`ffmpeg` / `ffprobe`（视频缩略图与转码、HEIC 处理需要，可放在 `tools/ffmpeg/` 或加入 PATH）。

```bash
git clone https://github.com/vonnoy/shiguang.git
cd shiguang

# 1) 构建前端（产物在 web/dist，release 时嵌入可执行文件）
cd web && npm ci && npm run build && cd ..

# 2) 构建后端（release 开启 thin LTO，首次约 4 分钟）
cargo build --release
cp target/release/shiguang ./shiguang            # Linux / macOS
# Windows（PowerShell）：Copy-Item target\release\shiguang.exe .\shiguang.exe

# 3) 配置（最少：家庭内网模式；Windows PowerShell 用 $env:SHIGUANG_DEPLOY_MODE="intranet" 等）
export SHIGUANG_DEPLOY_MODE=intranet
export SHIGUANG_MEDIA_DIR=./photos
export SHIGUANG_DATA_DIR=./data

# 4) 启动（Windows 为 .\shiguang.exe）
./shiguang
```

启动后打开：

| 入口 | 地址 | 说明 |
| --- | --- | --- |
| 回忆流 | `http://127.0.0.1:8787/` | 局域网用本机 IP 访问 |
| 后台整理 | `/admin` | `intranet` 免口令；`public` 需 `.env` 中 ≥8 位 `SHIGUANG_ADMIN_PASSWORD` |
| 上传 | `/upload` | 手机扫码（后台「数据」页有二维码） |
| 客厅电视 | `/tv` | 全屏轮播与遥控器操作 |

> 启动完成会打印一张 Rocket 风格的启动横幅：ASCII 标题 + 分组参数表（版本 / CPU 与 Tokio Worker / HTTP·HTTPS·HTTP3 / 目录与存储 / 后台任务等）。`SHIGUANG_LOG_FORMAT=json` 时不打印装饰文本，改为输出一条结构化的「拾光已就绪」日志；启动步骤细节默认降为 debug（`RUST_LOG=shiguang=debug` 查看）。

> 对外提供访问请使用 `SHIGUANG_DEPLOY_MODE=public` + HTTPS 反向代理（并建议设置 `SHIGUANG_VIEWER_PASSWORD`），详见 [DEPLOYMENT.md](DEPLOYMENT.md)。

### Docker

```bash
mkdir photos data
cp .env.example .env   # 按需修改（public 模式至少设置 SHIGUANG_ADMIN_PASSWORD）
docker compose up -d --build
```

- `./photos` 挂载为媒体目录，`./data` 为数据目录；镜像内置 Linux `ffmpeg`，以非 root 用户运行。
- 公网 HTTPS 可叠加 Caddy：`docker compose -f docker-compose.yml -f docker-compose.caddy.yml up -d --build`（设置 `SHIGUANG_DOMAIN`）。

## ⚙️ 配置

配置通过环境变量 / 启动目录的 `.env` 读取，改完重启生效。最常用：

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `SHIGUANG_DEPLOY_MODE` | `public` | `intranet` 家庭内网（免口令、默认监听 `0.0.0.0`）；`public` 对外部署（强制后台口令、默认只监听 `127.0.0.1`） |
| `SHIGUANG_MEDIA_DIR` / `SHIGUANG_DATA_DIR` | 当前目录 / `./data` | 媒体目录 / 数据库与派生文件目录 |
| `SHIGUANG_PORT` | `8787` | HTTP 端口 |
| `SHIGUANG_HTTPS_PORT` / `SHIGUANG_HTTP3` | `8443` / `on` | HTTPS(TCP) + HTTP/3(UDP)，设 `0/off` 关闭 |
| `SHIGUANG_ADMIN_PASSWORD` | 空 | 后台口令（public 必填 ≥8 位） |
| `SHIGUANG_VIEWER_PASSWORD` | 空 | 可选：浏览端访问口令（public） |
| `SHIGUANG_TRUST_PROXY` | 空 | 可信反向代理 IP / CIDR（启用转发头、Secure Cookie、真实 IP 限流） |
| `SHIGUANG_SLOW_STEP_MS` / `SHIGUANG_SLOW_REQUEST_MS` | `100` / `500` | 慢步骤 / 慢请求告警阈值（毫秒，0 = 关闭） |

完整环境变量表、API 摘要与已知限制见 **[docs/CONFIGURATION.md](docs/CONFIGURATION.md)**，带注释的样例见 [`.env.example`](.env.example)。

## 🏗️ 架构一览

```
浏览器 / 手机 PWA / TV
        │  HTTP 8787 · HTTPS 8443 (HTTP/1.1 + H2) · UDP 8443 (HTTP/3/QUIC)
        ▼
┌──────────────────── shiguang.exe（Rust · axum）────────────────────┐
│ bootstrap/mod.rs::run  启动步骤编排：日志 → 配置 → 实例锁 → 数据库 → 服务 │
│ http/router.rs     压缩 / 追踪 / 安全头 / 静态资源(ETag+304) / SPA    │
│ api/               handler：参数 → service → 统一信封 {code,message,data} │
│ service/           认证 / 扫描 / 上传 / 代理 / 备份 / 互动 / 打标…    │
│ repository/        所有 SQL（SQLite WAL + FTS5）                      │
│ client/ffmpeg.rs   ffmpeg / ffprobe 子进程封装（全局并发预算）        │
│ core/ · http/ · utils/   配置·状态·错误 / 路由·HTTPS·代理IP / Range·耗时追踪 │
└─────────────────────────────────────────────────────────────────────┘
        │                                   │
        ▼                                   ▼
  data/shiguang.db                 媒体目录（原文件不可改）
  data/{thumbs,proxies,live,trash,backups,tls}/
```

- 原文件、缩略图、显示代理严格分离：浏览端永远读取派生缓存或原文件流，不修改原始媒体。
- 后端分层铁律：`api`（不写 SQL）→ `service` → `repository`；所有 SQL 集中在 `src/repository/`。
- 源码模块：`bootstrap/`（启动 / 运行 / 退出步骤编排：`logging` / `banner` / `lifecycle` / `servers` / `shutdown`，`main.rs` 只负责调用）、`core/{config,error,state}`、`http/{router,http3,tls,client_ip}`、`utils/{stream,timing}`、`api` / `service` / `repository` / `client` / `models`。
- workspace 内部通用 crate（`crates/`）：`sg-timing`（请求耗时追踪：task-local 上下文 + `Step` 守卫）与 `sg-singleflight`（按 key 的异步互斥锁 / 单飞）。
- 所有请求带 `X-Request-Id` 与耗时追踪：`sg_timing` 目标输出结构化日志，按 `request_id` 串起请求（`http.request.completed` / `http.request.slow`）与 handler → service → repository 各步骤（`step.completed` / `step.slow`），耗时字段为 `duration_ms` / `duration_us`。

## 📚 文档

| 文档 | 内容 |
| --- | --- |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | 完整环境变量、API 摘要、已知限制与注意事项 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 架构与源码导读：启动链路、请求流程、媒体管线、前端架构、CSS 体系、数据流时序、文件地图 |
| [DEPLOYMENT.md](DEPLOYMENT.md) | 部署与运维手册：intranet / public 切换、反向代理（Caddy / Nginx）、Docker、备份恢复 SOP、故障排查、上线安全检查 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 开发进展、下一步计划与已知技术债 |
| [docs/PROGRESS.md](docs/PROGRESS.md) | **当前开发进度与交接**：已完成里程碑、分支 / PR 状态、下一步 M2 / M3 / M4 执行清单、验证命令与踩坑 |

## 🧪 开发与测试

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                  # 单测 + 集成测试（含 crates/ 下 sg-*）；同时经 ts-rs 重新生成 web/src/api/types/generated/
cargo audit                             # 依赖漏洞审计（忽略项见 .cargo/audit.toml）
cargo run --release --example bench_queries -- 1000000 20  # 100 万条媒体查询基准（10 万改 100000）

cd web
npm run lint                            # Biome（lint + 格式 + import 排序）
npm test                                # Vitest（16 个文件 70 项，含 Hook / 组件测试）
npm run test:coverage                   # 覆盖率报告（coverage/lcov.info）
npm run build                           # tsc --noEmit + Vite
npm run e2e                             # Playwright 冒烟 5 条 + 视觉回归 7 张（需先在根目录 cargo build；仓库只提交 -linux 基线）
```

CI（[.github/workflows/ci.yml](.github/workflows/ci.yml)）在每次提交与 PR 时执行：Ubuntu 全量检查（前端 lint / test / coverage / build → Rust fmt / clippy / test → Playwright E2E → npm audit + cargo audit）、Windows（clippy + test，覆盖 `cfg(windows)` 路径）、MSRV（`1.100.1` 的 `cargo check --all-targets`）。推送 `v*` tag 时 [release.yml](.github/workflows/release.yml) 自动构建并发布全平台二进制。Windows 也可一键检查：`powershell -File tools/check.ps1`（`tools/*.ps1` 仅 Windows）。

日常开发小技巧：

- 只改前端时用 `SHIGUANG_WEB_MODE=static ./shiguang.exe`，改完 `npm run build` 刷新即可，无需重编译 Rust。
- 定位慢接口：默认日志以 `event=http.request.slow` / `event=step.slow`（含 `duration_ms`、`threshold_ms`、`request_id` 等结构化字段）标出超阈值项；设置 `RUST_LOG=sg_timing=debug` 可查看每个 API 的完整步骤耗时（`api::* → service::* → repository::*`），分片上传日志会拆出 `receive_ms`（网络传输）与 `process_ms`（落盘）。
- 临时验证请把 `SHIGUANG_MEDIA_DIR` / `SHIGUANG_DATA_DIR` 指向 `%TEMP%` 副本，不要动真实 `data/` 与 `uploads/`。
- 前后端类型：前端 `web/src/api/types/` 由 Rust 模型经 ts-rs 生成到 `generated/`（改了 `src/models/` 或接口结构体后运行 `cargo test` 重新生成并提交；CI 会检查生成结果与仓库一致，生成文件不参与 Biome 检查）。
- 运行中的 exe 会锁文件：发布构建用 `CARGO_TARGET_DIR=target2 cargo build --release` 再复制。

## ⚠️ 已知限制（精简）

- 真机兼容性（iPhone Safari 多选 / 录像 / 全屏旋转 / Live Photo、Android、电视遥控器、Safari / Firefox）仍待更多实测；iPhone 相册多选视频时系统会先导出 / 转码，需等待几秒属正常。
- 大于 3840px 的照片统一以 3840px 显示代理呈现；需要代理的视频统一转码为最高 3840×2160（4K）H.264 MP4；原文件仍可下载，GIF 与 ≤3840 小图使用原文件。
- `.sgbackup` 只含数据库与配置 / 证书 / 回收站，**不包含原图**；归档为明文，请妥善保存。
- 无账号体系（`X-Viewer-Id` 仅用于设备隐藏与家庭身份）；会话保存在内存，重启后需重新登录。
- Windows 托盘 / 系统服务尚未提供（提供登录自启脚本 `tools/install-autostart.ps1`，仅 Windows）。
- **第三方外发（隐私）**：首页语录会请求 `v1.hitokoto.cn` / `dummyjson.com`，TV 天气默认使用浏览器定位请求 `api.open-meteo.com`（可在「外观与显示」关闭自动天气）；不向第三方发送照片或设备内容，CSP 仅放行这三处外域。
- **技术债**：`web/src/styles/orbit.css` 仍是全站最终覆盖层（约 8850 行；上传页专属样式已拆到随路由懒加载的 `upload-orbit.css`，`admin.css` 随后台懒加载），样式层叠体系继续收敛列在 [docs/ROADMAP.md](docs/ROADMAP.md)。

完整限制与注意事项见 [docs/CONFIGURATION.md](docs/CONFIGURATION.md#3-已知限制与注意事项)。

## 🗺️ Roadmap

- 真机回归（iPhone / Android / 电视遥控器）；CSS 重构配合视觉回归逐步扩大截图覆盖。
- CSS 体系进一步收敛、GET 短期缓存、响应式图片 **srcSet 已上线**后的进一步体积优化。
- 上传跨刷新 / 跨设备传输队列；Windows 托盘与服务化；PWA 离线体验增强；前后端类型自动生成。

完整计划与技术债见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## License

[MIT](LICENSE) © 2026 Felix
