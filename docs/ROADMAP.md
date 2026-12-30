# 路线图与已知技术债

> 本文记录项目当前状态、下一步计划与已知不足。环境变量与 API 见 [`docs/CONFIGURATION.md`](CONFIGURATION.md)，部署见 [`DEPLOYMENT.md`](../DEPLOYMENT.md)，架构见 [`docs/ARCHITECTURE.md`](ARCHITECTURE.md)。**当前开发进度、分支 / PR 状态与下一步交接清单见 [`docs/PROGRESS.md`](PROGRESS.md)。**

## 当前状态（v0.1.0）

- **后端**：分层 `api → service → repository`，SQLite WAL + 迁移 `0001~0015`（`0013` 为时间轴可见媒体部分索引与「今天新增」索引；`0014` 为归档计数预聚合表 `media_archive_counts` + 触发器增量维护，并移除不再使用的 `idx_media_visible_archive`；`0015` 清理被覆盖的冗余索引 `idx_media_tag_tag` / `idx_media_taken_at` / `idx_media_created_at`）；启动 `quick_check`、迁移前快照、运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint、退出收尾、单实例锁。文件监听触发**事件级增量扫描**（新增 / 修改 / 删除 / 改名；队列溢出退回全量）。启动完成打印 Rocket 风格启动横幅（版本 / CPU 与 Tokio Worker / 网络与协议 / 存储与外部工具 / 后台任务与功能），JSON 日志模式输出结构化就绪事件。
- **前端**：React 19 + TypeScript + Vite 8 + lucide-react + motion；深/浅双主题 + 大字模式；移动端 4 Tab；搜索浮层、年月跳转面板、上传队列跨页续传、TV 模式；一起看（TV 建房二维码 + 手机遥控器 / 跟看端 WebSocket 同步放映，服务端权威时间线，晚加入中途接入）；缩略图按 `srcSet` 加载 320 / 640 / 1280 响应式档位；上传页与后台专属 CSS 随路由懒加载。
- **验证**：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（单测 + 集成测试 + ts-rs 类型导出检查，含 workspace 内 `sg-singleflight` / `sg-timing`；缺少 `tools/ffmpeg` 时转码类用例自动跳过）、`cargo audit`（忽略项见 `.cargo/audit.toml`）、`npm run lint`（Biome）、`npm test`（16 文件 70 项）、`npm run test:coverage`、`npm run build`、`npm run e2e`（Playwright 冒烟 5 条 + 视觉回归 7 张；仓库提交 `-linux` 基线，CI ubuntu 对比，本地其它平台基线不提交）。CI：Ubuntu 全量 + Windows（`cfg(windows)` 路径）+ MSRV（1.100.1）+ 依赖审计；推送 `v*` tag 自动构建全平台二进制发布到 GitHub Releases。真机兼容性见下方「待验证」。

## 下一步计划

1. **真机回归**：iPhone Safari 相册多选（含多视频导出等待）/ 录像 / 全屏旋转 / Live Photo；Android / 电视 / 遥控器；TV 3840px 大图与 4K 视频代理复测；桌面 Edge 竖屏视频；HEIF EXIF/GPS 与非标准 Motion Photo。
2. **E2E 与视觉回归**：Playwright 视觉回归已落地（2026-12-30：首页深/浅、详情、TV、上传、后台、移动端首页 7 张基线，固定时钟/随机数/外部请求/EXIF 时间保证确定性）；下一步为继续精简 CSS 扩充覆盖并配合 `@layer` 拆分；macOS 产物签名 / 公证。
3. **性能与观测**：GET 级短期 SWR 缓存；视频预览预热；`orbit.css` 进一步按路由 / 组件收敛（详情、TV、列表样式目前仍为全局共用，拆分需截图回归）；把 `examples/bench_queries.rs` 的 10 万 / 100 万级基线纳入定期对比（当前 100 万条下 `archive_counts` 约 0.1ms，其余浏览查询亚毫秒级，`paths_created_between` 数毫秒）。
4. **可靠性与运维**：上传跨刷新 / 跨设备传输队列；孤儿缓存（thumbs / proxies / trash）清理巡检；后台展示数据库 `integrity_check` 结果；Windows 托盘图标 / 系统服务化；Docker 镜像发布到 GHCR。
5. **媒体与产品**：相似照片更多维度（模糊 / 连拍）与批量整理操作；响应式缩略图已上线，可继续评估视频预览预热与档位缓存策略；PWA 离线体验增强。一起看已上线（2026-12-30），后续可扩展：从合集 / 帖子 / 搜索结果直接发起房间、Cast / DLNA 投屏、弹幕或家庭聊天。
6. **工程化**：逐步清理 Biome 的 a11y / hooks 警告（当前为 warn 级）；`chrono` 替换为维护中的 `time` crate（当前 `cargo audit` 仅剩这条 unmaintained 告警，已在 `.cargo/audit.toml` 显式记录）。前后端类型生成已由 ts-rs 落地（2026-12-30）。

## 已知技术债

- **CSS 层叠体系**：上传页专属样式（约 1700 行）已拆到 `styles/upload-orbit.css` 随上传路由懒加载，`styles/admin.css` 随后台路由懒加载；`web/src/styles/orbit.css` 仍是全站最终覆盖层（约 8850 行 / 200KB，含编号小节与文件头章节索引），首页仍承载详情 / TV / 列表等全局规则，已识别精确重复约 1.7KB。后续方向：配合截图回归继续按页面 / 组件拆作用域，逐步移除死规则与 `!important`。
- **单文件体积**：`styles/orbit.css`（约 220KB）仍是最大的单体文件，改动需谨慎回归；此前偏大的前端 / 后端文件（`Timeline.tsx`、`useVideoPlayer.ts`、`UploadSections.tsx`、`DataSections.tsx`、`bootstrap.rs`、`api/upload.rs`、`api/admin/data.rs`、`service/trash.rs`、`core/config.rs`）已按职责拆分并补充注释。
- **前后端类型对齐**：已由 ts-rs 生成（`web/src/api/types/generated/`，`cargo test` 重新生成，CI 检查漂移）；新增接口结构体时记得加 `#[derive(TS)] #[ts(export)]`。
- **时间轴偶发自动滚动**（已修复）：首页区块高度被重新测量时，TanStack Virtual 会把首页行（index 0）的高度变化误判为「整行在视口上方」并调用 `applyScrollAdjustment` 把 `.timeline__scroll` 滚到底部。现已在 `Timeline.tsx` 给虚拟列表实例设置 `shouldAdjustScrollPositionOnItemSizeChange`，首页行永不触发滚动补偿；`web/e2e/visual.spec.ts` 增加 `expectTimelineAtTop` 回归断言。
- **无账号体系**：`X-Viewer-Id` 仅用于设备隐藏与家庭身份；会话保存在内存，重启需重新登录。
- **第三方外发**：首页语录请求一言 / DummyJSON；TV 天气默认使用浏览器定位请求 Open-Meteo（可在「外观与显示」关闭自动天气）；CSP `connect-src` 只放行这三处。
- **`.sgbackup` 明文且不含原图**：只含数据库、配置、证书、回收站；原图需另行备份。
- **Windows 专属脚本**：`tools/*.ps1` 仅 Windows；Linux / macOS 请使用等价命令或 Docker。
