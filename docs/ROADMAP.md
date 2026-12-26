# 路线图与已知技术债

> 本文记录项目当前状态、下一步计划与已知不足。环境变量与 API 见 [`docs/CONFIGURATION.md`](CONFIGURATION.md)，部署见 [`DEPLOYMENT.md`](../DEPLOYMENT.md)，架构见 [`docs/ARCHITECTURE.md`](ARCHITECTURE.md)。

## 当前状态（v0.1.0）

- **后端**：分层 `api → service → repository`，SQLite WAL + 迁移 `0001~0012`；启动 `quick_check`、迁移前快照、运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint、退出收尾、单实例锁。
- **前端**：React 19 + TypeScript + Vite 8 + lucide-react + motion；深/浅双主题 + 大字模式；移动端 4 Tab；搜索浮层、年月跳转面板、上传队列跨页续传、TV 模式与一起看。
- **验证**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（87 单测 + 29 集成；缺少 `tools/ffmpeg` 时转码类用例自动跳过）、`npm test`（6 文件 26 项）、`npm run build`；CI 在 ubuntu-latest 上自动执行。真机兼容性见下方「待验证」。

## 下一步计划

1. **真机回归**：iPhone Safari 相册多选（含多视频导出等待）/ 录像 / 全屏旋转 / Live Photo；Android / 电视 / 遥控器；TV 3840px 大图与 4K 视频代理复测；桌面 Edge 竖屏视频；HEIF EXIF/GPS 与非标准 Motion Photo。
2. **自动化 E2E**：用 Playwright 固化冒烟（首页加载、上传一张图、详情、主题切换、`/tv`、后台登录）。
3. **性能与观测**：watcher 事件级增量扫描（当前整目录遍历但已去逐文件查询）；GET 级短期 SWR 缓存；更小尺寸响应式中图档位 / 视频预览预热；10 万级媒体基准。
4. **可靠性与运维**：上传跨刷新 / 跨设备传输队列；孤儿缓存清理巡检；DB 体积与 `integrity_check` 后台展示；Windows 托盘图标 / 系统服务化。
5. **媒体与产品**：相似照片更多维度（模糊 / 连拍）与批量整理操作；响应式图片档位；PWA 离线体验增强。
6. **工程化**：前端 ESLint / Prettier（或 Biome）；前后端类型生成（JSON Schema / ts-rs）；`Config` 测试工厂替代结构体字面量；版本号与构建时间注入 UI。

## 已知技术债

- **CSS 层叠体系**：`web/src/styles/orbit.css` 作为全站最终覆盖层已累积到约 1.1 万行（含编号小节，文件头已加章节索引），`styles/admin.css` 再叠加一层；已识别精确重复约 1.7KB，但大扫除需要独立评估视觉回归。后续方向：按页面 / 组件拆分作用域，逐步移除旧文件中的死规则与 `!important`。
- **单文件体积**：`styles/orbit.css`（约 240KB）仍是最大的单体文件，改动需谨慎回归；前端/后端此前偏大的文件（`Timeline.tsx`、`useVideoPlayer.ts`、`UploadSections.tsx`、`DataSections.tsx`、`bootstrap.rs`、`api/upload.rs`、`api/admin/data.rs`、`service/trash.rs`、`core/config.rs`）已按职责拆分并补充注释。
- **前后端类型手写对齐**：`web/src/api/types/` 与 Rust `models/` 手动同步。
- **无账号体系**：`X-Viewer-Id` 仅用于设备隐藏与家庭身份；会话保存在内存，重启需重新登录。
- **第三方外发**：首页语录请求一言 / DummyJSON；TV 天气默认使用浏览器定位请求 Open-Meteo（可在「外观与显示」关闭自动天气）；CSP `connect-src` 只放行这三处。
- **`.sgbackup` 明文且不含原图**：只含数据库、配置、证书、回收站；原图需另行备份。
- **Windows 专属脚本**：`tools/*.ps1` 仅 Windows；Linux / macOS 请使用等价命令或 Docker。
