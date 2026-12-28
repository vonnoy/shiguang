# 拾光优化方案（工程化与发布 / 测试与质量保障 / 性能与可扩展性）

> 2026-12-26，基于 `main` 分支 `37dd282` 的代码核实。
> 工作量估算：**S** ≤ 0.5 天，**M** = 1–2 天，**L** = 3 天+。所有条目都先给「现状（含证据）」再给「方案 / 验收 / 涉及文件」，方便你逐条拍板。
> 说明：本文件是方案草稿，**未提交**到 git。

---

## ✅ 执行结果（2026-12-26 第二轮已全部完成）

用户拍板的 7 个决策：① Release 全平台（Windows / Linux / macOS aarch64 + x86_64）；② 接受 Biome 全量格式化；③ E2E 并入现有 CI 且提前到单测工作之前；④ 增量扫描一次做全（含删除 / 改名）；⑤ 缩略图三档 320 / 640 / 1280 全加；⑥ 做 CSS 拆分；⑦ 审计告警当次修。

| 编号 | 状态 | 实施摘要 |
| --- | --- | --- |
| A1 | ✅ | `ci.yml` 新增 `windows` job（clippy + test）、`msrv` job（1.100.1 `cargo check --all-targets`） |
| A2 | ✅ | `release.yml`：`v*` tag → Windows x64 / Linux x64 / macOS aarch64 / macOS x86_64 压缩包 + GitHub Release；校验 tag 与 `Cargo.toml` version |
| A3 | ✅ | `dependabot.yml`；CI 跑 `npm audit --omit=dev --audit-level=high` 与 `cargo audit`；`.cargo/audit.toml` 记录 chrono unmaintained 豁免 |
| A4 | ✅ | Biome 2.6（format + lint + import 排序）；`biome.json` 将 `useExhaustiveDependencies` / `noArrayIndexKey` / 部分 a11y 规则降为 warn；修掉 `MediaCard` Rules of Hooks 违规等真实问题 |
| A5 | ✅ | `Dockerfile` / `docker-compose.yml` 的 Rust 镜像改为 `rust:1.100.1-bookworm`；MSRV job 验证通过 |
| A6 | ✅ | `build.rs` 注入 git sha / describe / 构建时间；`/api/health` + 后台健康概览展示 |
| A7 | ✅ | `tokio` features 从 `full` 收敛为显式 9 项 |
| A8（新增） | ✅ | 审计修复：sqlx 0.8 → 0.9.1（60 处动态 SQL 包 `sqlx::AssertSqlSafe`）、libsqlite3-sys 0.30 → 0.40，`cargo audit` 0 漏洞 |
| B1 | ✅ | jsdom + Testing Library + jest-dom + `@vitest/coverage-v8`；`vite.config.ts` test 配置（`include` 限定 `src/**/*.test.*`，避免吃进 e2e） |
| B2 | ✅ | 新增 9 个测试文件（偏好、下拉刷新、多选、上传队列、两个无限滚动 Hook、两个播放器 Hook、client 异常分支）→ 15 文件 66 项，覆盖率基线 Statements 15.8% / Lines 16.4% |
| B3 | ✅ | Playwright 5 条冒烟（含上传 PNG、CSS chunk 加载断言）；`e2e/` 在 `web/` 内、由 `webServer` 启动真实 debug 二进制（`SHIGUANG_WEB_MODE=static`） |
| B4 | ✅ | 新增 `tests/api/robustness.rs`（5 条）与 `tests/api/incremental.rs`（1 条）→ 89 单测 + 35 集成 |
| B5 | ✅ | `npm run test:coverage`；CI 上传 `web/coverage/lcov.info` artifact（不设阈值） |
| C1 | ✅ | watcher 事件路径 → 防抖合并 → 增量扫描（新增 / 修改 / 删除 / 改名）；目录 / 溢出 / `need_rescan` 退回全量；`pending_paths` 合并补跑；集成测试覆盖全流程 |
| C2 | ✅ | `?w=320\|640\|1280` 懒生成 + 三档独立 ETag + 304；前端 `srcSet` / `sizes`（MediaCard）+ TV 1280 档；集成测试校验尺寸 |
| C3 | ✅ | `examples/bench_queries.rs`；**发现索引未被选中的真实问题**：加 `INDEXED BY idx_media_visible_taken`、行值游标 `(taken_at, id) < (?, ?)`、`migrations/0013` 归档表达式部分索引，首屏 119ms → 个位数 ms（详见下表） |
| C4 | ⚠️ 部分 | `admin.css` 随后台懒加载；上传页第 13 / 41 节（约 1700 行，全为 `.upload*` / `.staged*`）拆到 `upload-orbit.css` 随上传路由懒加载。首页 CSS gzip 67.7KB → 60.1KB（**-11.3%**，未达方案自定的 30% 门槛）；剩余 `orbit.css` 约 9500 行规则被详情 / TV / 列表共用，继续拆需要截图回归，已记录到 ROADMAP |
| C5 | ✅ | 缓存头 / 条件请求矩阵写入 `docs/CONFIGURATION.md`；测试覆盖 ETag / 304 / If-Range / Range |
| C6 | ✅ | `/api/health` 与健康概览增加 `db_bytes` / `wal_bytes`；数据页展示 |

**最终校验**：`cargo fmt --check` ✅、`cargo clippy --all-targets -- -D warnings` ✅、`cargo test`（89 + 35）✅、`cargo audit`（0 漏洞）✅、`cargo +1.100.1 check --all-targets` ✅、`npm run lint` ✅（0 error / 107 warn）、`npm test`（15 文件 66 项）✅、`npm run build` ✅、`npm run e2e`（5 条）✅。

### C3 基准发现与修复（10 万条合成媒体，release，`cargo run --release --example bench_queries -- 100000 20`）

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

修复后查询计划：`list_stream` 首屏 `SCAN media USING INDEX idx_media_visible_taken`（直接按索引顺序，无临时 B 树；带游标时为 `SEARCH ... (taken_at<?)`）；`archive_counts` `SEARCH media USING INDEX idx_media_visible_archive`（GROUP BY / ORDER BY 不再需要临时 B 树；该索引已在 `0014` 中被预聚合表替代，见下）。

> 根因：SQLite 3.54 在没有统计信息时，对 `live_companion_of IS NULL` 偏好 `idx_media_live_companion` 等值索引 + 临时 B 树排序，即使迁移 0012 已建好完全匹配的部分索引 `idx_media_visible_taken`（`EXPLAIN QUERY PLAN` 实测：`SEARCH ... USING INDEX idx_media_live_companion (live_companion_of=?)` + `USE TEMP B-TREE FOR ORDER BY`，ANALYZE 后也一样）。修复方式：
> 1. `list_stream` / `list_page` / `latest` / `neighbors` 加 `INDEXED BY idx_media_visible_taken`；
> 2. `filter_condition` 与 `list_page` / `neighbors` 的游标条件改为 SQLite 行值比较 `(taken_at, id) < (?, ?)`，让部分索引可做范围查找（`SEARCH ... (taken_at<?)`，正向 / 反向扫描都免排序）；
> 3. `migrations/0013_timeline_partial_indexes.sql` 新增归档表达式部分索引 `idx_media_visible_archive ON media (taken_local_year, substr(taken_local_md, 1, 2)) WHERE ...`，`archive_counts` 加 `INDEXED BY`，分组 / 排序直接走索引。

### 2026-12-28 追加：100 万级基准 / 归档预聚合 / Rocket 风格启动横幅

**100 万条合成媒体基准**（`cargo run --release --example bench_queries -- 1000000 20`，release）：

| 查询 | 优化前 p50 | 优化后 p50 |
| --- | --- | --- |
| archive_counts（归档统计） | 490.8ms | 0.096ms |
| list_stream 首屏 / 翻页 / 正序 | 0.57~0.67ms | 0.31~0.36ms |
| list_page 首屏 | 0.61ms | 0.32ms |
| latest / neighbors | 0.07~0.13ms | 0.04~0.07ms |
| on_this_day_years | 0.84~0.96ms | 0.73~0.76ms |
| paths_created_between（今天新增） | 5.1ms | 3.4ms |

改进（验证：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 93 单测 + 36 集成全绿）：

1. `migrations/0014_archive_counts_summary.sql`：新增预聚合表 `media_archive_counts (taken_local_year, month, count)`，由 `media` 的 INSERT / UPDATE / DELETE 触发器按行增量维护（覆盖软删 / 恢复 / 年月变更 / Live 伴生视频 / 物理删除）；`archive_counts` 直接读表，带 `exclude_viewer` 时在汇总值上减去该设备隐藏条数；删除不再被任何查询使用的 `idx_media_visible_archive`（100 万条写入耗时从 55s 降到 39s）。
2. `src/repository/media/queries.rs`：`archive_counts` 改为读取预聚合表（查询计划 `SCAN media_archive_counts`，查询代价与媒体总量无关）。
3. `examples/bench_queries.rs`：新增「archive_counts + 排除隐藏设备」计时项并更新查询计划输出；`tests/api/archive_counts.rs` 覆盖触发器维护路径。

**启动日志优化（Rocket 风格启动横幅）**：
- 新增 `src/bootstrap/banner.rs`：启动末尾打印 ASCII 标题 + 四组参数表（运行环境 / 网络与协议 / 存储与外部工具 / 后台任务与功能）；交互式终端带 ANSI 颜色（Windows 自动开启 VT），`NO_COLOR` / `TERM=dumb` / 非 TTY 退化为同布局纯文本；`SHIGUANG_LOG_FORMAT=json` 时输出一条结构化「拾光已就绪」事件；开启 `SHIGUANG_LOG_FILE` 时额外记录一条「服务已就绪」。
- 启动步骤的逐条 `info` 日志（配置摘要、数据库检查、TLS / HTTPS / HTTP3 启动、文件监听、扫描开始 / 结束、Live 配对、迁移前备份等）降为 `debug`，告警与错误保持原级别；`servers` 记录 HTTPS / HTTP3 实际启动状态与证书来源供横幅展示。

### C4 实测数据

| 指标 | 拆分前 | 拆分后 |
| --- | --- | --- |
| 首页 `index-*.css` 原始 / gzip | 398,250 B / 67,727 B | 346,775 B / 60,053 B（**-11.3% gzip**） |
| 按需加载 `Admin-*.css`（gzip） | — | 4,656 B |
| 按需加载 `UploadPage-*.css`（gzip） | — | 5,030 B |
| `orbit.css` 行数 | 11,215 | 9,503（+ `upload-orbit.css` 1,720 行） |

---

## 0. 优先级总览

| 编号 | 项目 | 方向 | 优先级 | 工作量 | 风险 | 收益 |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | CI 增加 Windows 测试矩阵 | 工程化 | P0 | S | 低 | 覆盖 Windows 专属代码路径 |
| A2 | Release 工作流：tag 自动构建并上传 GitHub Releases | 工程化 | P0 | M | 低 | “单 exe”真正开箱即用；展示加分 |
| A3 | Dependabot + `cargo audit` + `npm audit` | 工程化 | P1 | S | 低 | 供应链风险可见 |
| A4 | 前端 lint/format：Biome | 工程化 | P1 | M | 低-中 | 统一风格、提前拦住低级错误 |
| A5 | MSRV 校验 + Docker Rust 镜像版本核对 | 工程化 | P1 | S | 低 | 兑现 `rust-version` 声明；避免 Docker 构建失败 |
| A6 | 版本 / 构建信息注入（git sha、日期） | 工程化 | P2 | S | 低 | 排障与发布可追溯 |
| A7 | 收敛 `tokio` features | 工程化 | P2 | S | 低 | 减少依赖面与编译时间 |
| B1 | 前端测试基础设施（jsdom + Testing Library + coverage） | 测试 | P0 | S | 低 | 解锁组件 / Hook 测试 |
| B2 | 关键前端逻辑单测（6 组） | 测试 | P0 | M | 中 | 锁住上传队列 / 播放器 / 分页逻辑 |
| B3 | Playwright E2E 冒烟（5 条） | 测试 | P1 | M–L | 中 | 端到端回归 + 后续视觉对比的基础 |
| B4 | 后端集成测试补边界 | 测试 | P1 | S–M | 低 | 覆盖异常与并发边界 |
| B5 | 覆盖率仪表盘（非门禁） | 测试 | P2 | S | 低 | 看清趋势 |
| C1 | 事件级增量扫描 | 性能 | P0 | M–L | 中 | 大库新增 1 张图不再全量遍历 |
| C2 | 响应式缩略图档位（320 / 640 / 1280） | 性能 | P1 | M | 中 | 高 DPR / 大屏清晰度与流量平衡 |
| C3 | 大库基准与查询计划回归 | 性能 | P1 | M | 低 | 有数据再优化，防止回退 |
| C4 | 前端首屏样式体积（按路由拆分 CSS） | 性能 | P2 | M | 中高 | 首页 CSS 传输量下降 |
| C5 | 缓存头 / 条件请求矩阵审计 | 性能 | P2 | S | 低 | 缓存行为一致、可预期 |
| C6 | 运行期可观测性补充（DB/WAL 体积等） | 性能 | P3 | S | 低 | 数据页更完整 |

**建议推进顺序**（先做低风险高收益，再动性能）：

1. **第一批（约 1 天，全低风险）**：A1 → A2 → A3 → A5 → A7 → B1
2. **第二批（约 2–3 天）**：A4（单独 commit）→ B2 → B3 → B4
3. **第三批（性能，先测量再改）**：C3（先建基准）→ C5 → C1 → C2
4. **视情况**：C4（依赖 B3 的截图回归兜底）、A6、B5、C6

---

## A. 工程化与发布

### A1. CI 增加 Windows 测试矩阵（P0 / S / 低风险）

**现状**
- `.github/workflows/ci.yml` 只有一个 job，`runs-on: ubuntu-latest`。
- 存在 Windows 专属代码路径，目前只在本地验证：
  - `src/bootstrap/shutdown.rs:36` `#[cfg(windows)]`（控制台关闭 / 注销 / 关机信号）；
  - `src/service/upload/mod.rs:205` `#[cfg(windows)]` `free_space_bytes`；
  - 文件监听 / 路径规范化（`src/service/watcher.rs` 的 `normalize_path`）、Windows 保留文件名规则（`src/service/upload/paths.rs`）等。
- `src/http/router.rs:33` `#[folder = "web/dist"]`：rust-embed 需要 `web/dist` 存在才能编译，因此 Windows job 也要先构建前端（与 ubuntu job 步骤一致）。

**方案**
- `ci.yml` 保留现有 ubuntu job（`fmt` 只跑一次即可，跨平台一致）；新增 `windows` job：
  - `runs-on: windows-latest`
  - steps：checkout → setup-node 24（缓存 `web/package-lock.json`）→ `web/` 下 `npm ci && npm run build`（Windows job 可跳过 `npm test`，单测已在 ubuntu 跑）→ Rust stable → `cargo test`（可加 `cargo clippy --all-targets -- -D warnings`）。
  - 复用 `Swatinem/rust-cache@v2` 的 Windows 缓存目录。
- 预计 Windows job 耗时 6–10 分钟（首次编译依赖），后续靠缓存下降。

**验收**
- PR 上 ubuntu + windows 两个 job 都绿；故意改坏 `cfg(windows)` 分支能被 PR 拦截。

**涉及文件**：`.github/workflows/ci.yml`

---

### A2. Release 工作流：tag 自动构建并上传 GitHub Releases（P0 / M / 低风险）

**现状**
- `.github/` 下只有 `ci.yml`，没有任何发布流程；README「快速开始」要求用户自装 Rust ≥ 1.100.1 + Node 20+ 自行编译。
- 项目卖点是「拷贝一个 exe 就能跑」，但没有可直接下载的 Windows / Linux 二进制；对求职展示也不友好。

**方案**
- 新增 `.github/workflows/release.yml`：
  - 触发：`on: push: tags: ['v*']`，加 `workflow_dispatch` 便于预演；`permissions: contents: write`。
  - 构建矩阵（先 Windows + Linux，macOS 可选后加）：

    | 平台 | runner | 产物名 | 备注 |
    | --- | --- | --- | --- |
    | Windows x86_64 | `windows-latest` | `shiguang-windows-x86_64.zip` | 含 `shiguang.exe` + README + `.env.example` |
    | Linux x86_64 | `ubuntu-22.04` | `shiguang-linux-x86_64.tar.gz` | 用较老 glibc 提升兼容性；产物为 `shiguang` + 同上 |

  - 每 job：`npm ci && npm run build` → `cargo build --release --locked`（release profile 已开启 `lto`/`strip`）；打包后调用 `softprops/action-gh-release@v2`（或 `gh release upload`）上传到 tag 对应 Release（先草稿或直接发布由你定）。
  - 可选：`release.yml` 中校验 tag 版本与 `Cargo.toml` 的 `version` 一致（配合 A6）。

**验收**
- 在分支或测试 tag（如 `v0.1.0-rc.1`）触发，产出一个 Draft Release，里面有两个平台的压缩包；下载解压后按 README 可启动。

**注意点**
- ffmpeg 不随包分发（Windows 用户需自备 `tools/ffmpeg/` 或 PATH），README 已说明，Release 说明里再写一次。
- macOS 二进制未签名会被 Gatekeeper 拦，如果加 macOS 需在说明里写清楚。
- 预计每个平台首次构建 3–5 分钟（含前端 + release 编译）。

**涉及文件**：新增 `.github/workflows/release.yml`

---

### A3. Dependabot + 依赖审计（P1 / S / 低风险）

**现状**
- `.github/` 下只有 `workflows/`，无 `dependabot.yml`；CI 无 `cargo audit` / `npm audit`。

**方案**
- 新增 `.github/dependabot.yml`：`cargo`（目录 `/`，weekly）、`npm`（目录 `/web`，weekly）、`github-actions`（目录 `/`，weekly）；用 `groups` 把 minor/patch 合并成一个 PR，减少噪音。
- CI 增加独立 job 或步骤：
  - `rustsec/audit-check@v2`（需 `token: ${{ secrets.GITHUB_TOKEN }}`）或 `cargo install cargo-audit && cargo audit`；
  - `npm audit --omit=dev --audit-level=high`（先只审生产依赖，dev 依赖噪音大，后续再收紧）。
- 本地等价命令写入 `docs/DEPLOYMENT.md` 或 README 开发小节。

**验收**
- 每次 push/PR 运行审计；若当前已有告警，先处理或记录豁免（`audit.toml`）。

**风险**：若当前依赖已有已知漏洞，会立刻红灯；建议先本地跑一次看基线。

**涉及文件**：新增 `.github/dependabot.yml`，修改 `.github/workflows/ci.yml`

---

### A4. 前端 lint / format：Biome（P1 / M / 低-中风险）

**现状**
- `web/package.json` 只有 `dev / build / preview / test` 四个脚本；`web/` 下无 ESLint / Biome / Prettier 配置。
- 现有代码风格：2 空格缩进、单引号、无分号、无尾随逗号（从源码观察）。

**方案**
- 添加 devDependency `@biomejs/biome` 与 `web/biome.json`：
  - formatter：与现状对齐（`indentStyle: "space"`, `indentWidth: 2`, `quoteStyle: "single"`, `semicolons: "asNeeded"`, `lineWidth: 100` 左右——先跑再定，避免大面积重排）；
  - linter：`recommended: true`；`files.includes` 限定 `src/**` 与 `vite.config.ts`，排除 `dist`、`data`、`uploads`、`e2e`（若后续有）。
- `web/package.json` 增加 `"lint": "biome check src vite.config.ts"`、`"format": "biome format --write src vite.config.ts"`；CI 前端 job 加 `npm run lint`。
- **落地策略（重要）**：先只加 lint（不改存量格式）跑一次看基线违规数 → 可自动修复的单独 commit（`biome check --write`，人工审 diff）→ 其余逐条修或对个别规则临时关闭。第一次格式化的 diff 可能很大，务必单独提交，不要和功能改动混在一起。

**验收**
- `npm run lint` 通过且纳入 CI；`npm run format` 不产生无意义改动。

**涉及文件**：`web/package.json`、`web/package-lock.json`、新增 `web/biome.json`、`.github/workflows/ci.yml`

---

### A5. MSRV 校验 + Docker Rust 镜像版本核对（P1 / S / 低风险）

**现状**
- `Cargo.toml:5` 声明 `rust-version = "1.100.1"`；README 写「Rust ≥ 1.100.1」。
- CI 用 `dtolnay/rust-toolchain@stable`（当前 1.101），**没有**验证 1.100.1 能否编译。
- `Dockerfile:12` 与 `docker-compose.yml` 默认 `RUST_IMAGE=rust:1.100-bookworm`——官方 `1.100` tag 通常跟随最新补丁版，**需实机 `docker build` 验证**它是否 ≥ 1.100.1；若不是，构建会因为 MSRV 直接失败。

**方案**
- CI 增加 `msrv` job：`dtolnay/rust-toolchain@1.100.1` + `cargo check --all-targets`（只需 check，不跑测试，省时间；缓存可复用）。
- Docker：实机验证 `rust:1.100-bookworm` 的 `rustc --version`；若不足则改为 `rust:1.100.1-bookworm`（或把 `Cargo.toml` 的 `rust-version` 调整到与镜像一致的最小值）。
- 可选：加 `rust-toolchain.toml` 固定稳定版通道（不影响使用 stable 的用户，只影响 rustup 用户）。

**验收**
- `msrv` job 绿；干净环境 `docker compose build` 成功。

**涉及文件**：`.github/workflows/ci.yml`、`Dockerfile`、`docker-compose.yml`（按需）

---

### A6. 版本 / 构建信息注入（P2 / S / 低风险）

**现状**
- `src/api/mod.rs` 的 `health` 返回 `env!("CARGO_PKG_VERSION")`（固定 `0.1.0`）；UI 不显示版本；release tag 与 Cargo version 靠人工同步（ROADMAP 已列）。

**方案**
- 新增 `build.rs`：尝试 `git rev-parse --short HEAD` / `git describe --tags --always --dirty` 与构建日期，`println!("cargo:rustc-env=SHIGUANG_GIT_SHA=...")`；没有 git 时回落 `"unknown"`。
- `/api/health` 增加 `version` / `git_sha` / `build_time`；后台「数据」或「关于」位置展示；release 工作流校验 tag 与 `Cargo.toml` 版本一致（不一致则失败）。

**验收**：`/api/health` 能看到 git sha；打 tag 时版本不匹配会被 release 工作流拦住。

**涉及文件**：新增 `build.rs`、`src/api/mod.rs`、`web/src/pages/admin/...`、`.github/workflows/release.yml`

---

### A7. 收敛 `tokio` features（P2 / S / 低风险）

**现状**
- `Cargo.toml:34` `tokio = { version = "1", features = ["full"] }`。
- 实际使用（grep `tokio::`）：`fs`、`net`（TcpListener）、`signal`、`sync`（Mutex/Semaphore/oneshot/mpsc）、`time`、`process`（Command）、`task`（spawn/JoinSet/spawn_blocking）、`io-util`（AsyncWriteExt/AsyncReadExt/tokio::io）、`macros`（`#[tokio::main]`、`select!`）、`rt-multi-thread`。

**方案**：改为显式列表：
`features = ["rt-multi-thread", "macros", "net", "fs", "io-util", "sync", "time", "process", "signal"]`，`cargo check --all-targets` 验证。可顺带在 `[lints.clippy]` 里开少量规则（可选，不强求）。

**验收**：编译与全部测试通过；`cargo tree` 体积无异常。

**涉及文件**：`Cargo.toml`

---

## B. 测试与质量保障

### B1. 前端测试基础设施（P0 / S / 低风险）

**现状**
- `web/package.json` devDependencies 只有 `vitest`，没有 `jsdom`、`@testing-library/react`；`find web/src -name "*.test.*"` 只有 6 个文件，全是纯函数测试（`api/client`、`format`、`timeline/layout`、`upload/sha256`、`upload/transfer`、`weather`）。
- `web/vite.config.ts` 没有 `test` 配置段。

**方案**
- devDependencies 新增：`jsdom`、`@testing-library/react`、`@testing-library/user-event`、`@testing-library/jest-dom`、`@vitest/coverage-v8`（可选）。
- `vite.config.ts` 加 `test` 配置：默认 `environment: 'node'`（保持现有纯函数测试快），需要 DOM 的文件顶部写 `// @vitest-environment jsdom`（或按 `environmentMatchGlobs`）；`setupFiles` 引入 `@testing-library/jest-dom/vitest`。
- 新增 scripts：`"test:coverage": "vitest run --coverage"`；CI 可跑 coverage 但**不设硬阈值**（先看数据）。

**验收**：`npm test` 仍绿；能运行 `.test.tsx` 测试；coverage 报告可生成。

**涉及文件**：`web/package.json`、`web/vite.config.ts`、新增 `web/src/test/setup.ts`

---

### B2. 关键前端逻辑单测（P0 / M / 中风险）

**现状与目标**（按「价值 / 成本」排序，可拆成 3 个 PR）：

| # | 目标 | 要点 | 依赖 |
| --- | --- | --- | --- |
| 1 | `pages/timeline/preferences.ts` | 读写 / 非法值回退 / storage 抛异常时回退默认值；mock localStorage 即可 | 无（纯函数） |
| 2 | `pages/timeline/usePullToRefresh.ts` | 阈值 54px、阻尼 0.45、900ms 冷却、非顶部不触发、松手复位 | `renderHook` + fake timers + touch 事件 |
| 3 | `pages/upload/useUploadQueue.ts:140` `runQueue` | 并发 2、失败重试、`reset` 清理 previews/abort、`onAuthExpired` 触发、卸载不 setState | mock `api/upload` 与 `transfer`，fake timers |
| 4 | `hooks/useInfiniteFeed.ts` / `useInfiniteMedia.ts` | 游标翻页、方向切换重置、锚点参数、过期响应丢弃（`requestSeq`）、abort | mock `api/feed` / `api/media` |
| 5 | `components/video/` 子 Hook | `useUiVisibility`（播放中隐藏、暂停强制显示、交互中不隐藏）；`usePlaybackControls`（倍速循环、静音恢复上次音量、seek 夹取 [0, duration]） | stub videoRef 对象 + fake timers（jsdom 不支持真实播放） |
| 6 | `api/client.ts` 补充 | 401/超时/非信封响应/AbortSignal 分支（现有 `client.test.ts` 基础上加） | 无 |

**验收**
- 上述 6 组覆盖主要分支；`npm test` 总时长控制在 ~10s 内；每个新增测试文件保持独立、无网络请求。

**风险**：jsdom 对 `<video>`、`ResizeObserver`、`matchMedia` 支持有限，需要少量 stub。

**涉及文件**：新增 `web/src/**/*.test.ts(x)`

---

### B3. Playwright E2E 冒烟（P1 / M–L / 中风险）

**现状**
- 无任何 E2E 配置（`web/package.json` 无 `@playwright/test`，无配置文件）；`ROADMAP.md` 已列为计划。

**方案**
- 依赖：`@playwright/test`（devDep，放在 `web/` 内，复用现有 `node_modules`）；配置 `web/playwright.config.ts`（`testDir: './e2e'`，chromium 单浏览器）。
- 服务启动：`globalSetup` 或 `webServer` 用临时目录启动真实二进制：
  - 先 `cargo build`（debug 即可）+ `npm run build`；
  - 环境变量：`SHIGUANG_DEPLOY_MODE=public`、`SHIGUANG_ADMIN_PASSWORD=test-password-123`、`SHIGUANG_UPLOAD_PASSWORD` 同值或省略、`SHIGUANG_MEDIA_DIR=<临时目录>`、`SHIGUANG_DATA_DIR=<临时目录>`、`SHIGUANG_WEB_MODE=static`、`SHIGUANG_WEB_DIR=web/dist`、`SHIGUANG_PORT=18787`、`SHIGUANG_HTTPS_PORT=0`、`SHIGUANG_BACKUP_HOURS=0`。
  - 不需要 ffmpeg（上传一张生成的 PNG 即可测扫描/缩略图/详情；跳过视频相关）。
- 用例（5 条，均为「冒烟」级别）：
  1. 打开 `/`：页面标题 / 品牌出现，空库时显示空状态或时间轴；
  2. `/upload` 输入管理员在上传页的口令（若设了）→ 选择生成的 PNG 上传 → 完成后回首页能看到这张图；
  3. 打开媒体详情 → 切换浅/深色主题 → 打开搜索面板（`/` 或 ⌘K）并关闭；
  4. `/tv` 页面可加载（不报错）；
  5. `/admin` 未填口令时被挡，填 `test-password-123` 后进入后台。
- 测试夹具：`globalSetup` 用 base64 写一个 16×16 合法 PNG 到临时目录，避免提交二进制文件。
- CI：在 ubuntu job 的 Rust 测试之后加 step（或独立 `e2e` job）：`cd web && npx playwright install --with-deps chromium && npx playwright test`。

**验收**
- 5 条用例在 CI 稳定通过（连续 5 次不 flaky）；失败时产出 trace/screenshot artifact。

**风险**
- CI 耗时增加 2–4 分钟；
- 前端有 motion 动画（`AnimatePresence` 等）可能导致等待不稳——测试里用 `prefers-reduced-motion` 或等待具体元素可见。

**涉及文件**：`web/package.json`、新增 `web/playwright.config.ts`、`web/e2e/*.spec.ts`、`.github/workflows/ci.yml`

---

### B4. 后端集成测试补边界（P1 / S–M / 低风险）

**现状**
- `tests/api/` 已有 11 个文件、29 个集成用例，覆盖面其实很广：CORS、CSRF 同源校验、可信代理 + Secure Cookie、访客口令门、上传（分片续传/取消/配额/限流/秒传）、Live Photo（iOS/Android）、代理（HEIC/HEVC/超大图）、隐藏、备份/ETag/304、自动打标、帖子、互动、家庭动态。

**尚缺的边界（实施前先逐项确认是否已有用例）**
1. Range 端到端：`GET /api/media/{id}/file` 与 `/view` 的 `206`、`416`（`Content-Range: bytes */len`）、`If-Range` 不匹配回退 `200` —— 目前只有 `src/utils/stream.rs` 单测 + `tests/api/data.rs` 的 ETag/304，缺端点级组合。
2. 并发 / 竞态：同一 `id` 并发移入回收站、恢复与彻底删除并发、`relocate_missing` 与扫描并发。
3. 异常输入：`relocate_missing` 原路径含 `..` / 绝对路径（`paths.rs` 单测覆盖路径规范化，但接口级鉴权 + 文件落盘行为可补）、上传伪造魔数 + 大小超限、备份导入截断 / 损坏清单。
4. 静态资源：SPA fallback、安全响应头（CSP / `X-Content-Type-Options` 等）断言、静态文件 304。
5. 配置 / 启动：`public` 模式下弱口令拒绝启动（`core/config.rs` 有单测但走的是 `DeployMode::parse`，可补配置校验用例）。

**验收**：新增用例全部进现有 `tests/api/`，`cargo test` 时间可控（< 40s）。

**涉及文件**：`tests/api/*.rs`

---

### B5. 覆盖率仪表盘（P2 / S / 低风险）

- 本地 / CI 可选：`cargo llvm-cov --all-targets`（需安装 `cargo-llvm-cov`）与 `npm run test:coverage`；作为 artifact 上传，**不设硬阈值**，先观察趋势，再挑覆盖率最低的关键模块补测试。

---

## C. 性能与可扩展性

### C1. 事件级增量扫描（P0 / M–L / 中风险）

**现状**
- `src/service/watcher.rs:29` `spawn()`：`notify` 回调里只判断「事件是否相关」（`event_is_relevant`，`:84`），通过无类型 channel `()` 通知防抖循环；防抖 600ms / 最长 3s 后调用 `scanner.ensure_scan_soon()`。
- `src/service/scanner/mod.rs:109` `try_start()`：同一时间只跑一个扫描；`:163` `pending_scan: AtomicBool` 合并「扫描期间又来请求」的情况。
- `src/service/scanner/scan.rs:54` `run_scan()`：每次都 `collect_media_files` 全量遍历（`:59`），载入全部 `MediaRow` 建索引，逐文件走 `process_file`（`:130`），结束后还会跑 `pair_live_photos`（`pairing.rs:92`，全局查询可见照片 + 未配对视频）和 `mark_missing_files`（`pairing.rs:254`，对全部记录做存在性比对）。
- 触发来源：启动、手动 `POST /api/scan`、上传完成（`ensure_scan_soon`）、watcher。
- `ROADMAP.md` 已把「事件级增量扫描」列为计划。

**方案（分两期，降低风险）**

*第一期：新增 / 修改走增量，删除 / 改名 / 溢出事件回退全量*
1. `watcher.rs`：`event_is_relevant` 改为 `relevant_paths(event, media_dir, data_dir) -> Vec<PathBuf>`（保持现有过滤规则：忽略 Access、数据目录、`web/` 项目目录、跳过目录名；只保留白名单扩展名）。channel 改为 `mpsc::unbounded_channel::<WatchEvent>`，其中 `WatchEvent { paths: Vec<PathBuf>, rescan_all: bool }`；防抖循环把窗口内的事件路径合并进 `HashSet<PathBuf>`（`rescan_all = true` 当 `EventKind::Other` / `Flag::Rescan` / 路径为空）。
2. `ScannerService`：
   - 增加 `pending_paths: Mutex<HashSet<PathBuf>>` 与 `pending_full: AtomicBool`；
   - 新增 `pub fn ensure_incremental_soon(self: &Arc<Self>, paths: Vec<PathBuf>)` 与 `try_start_incremental`；`ensure_scan_soon` / `try_start`（启动、手动 `/api/scan`、上传完成后）保持全量含义不变；
   - 扫描结束后：若有 `pending_full` → 全量；否则 `pending_paths` 非空 → 只处理这些路径。
3. `scan.rs` 增加 `run_scan_incremental(paths: Vec<PathBuf>)`：
   - 不调用 `collect_media_files`；对每个路径：算 `relative_path` → 若在跳过规则内则忽略；若文件不存在 → 标记该路径缺失（新函数 `mark_missing_paths(&[String])`，语义等价于 `mark_missing_files` 对该路径的结果）；若是目录 → 回退全量（或枚举目录内文件）；
   - 已存在：`find_by_path(rel)` 单点查询（不用载入全表）→ 调 `process_file(file, rel, existing)`（复用现有 mtime/size/缩略图/哈希逻辑）；
   - 结束后：只对受影响的目录 / 文件做 Live Photo 配对（`pair_live_photos` 目前是全局查询，先保留全局调用——它只读可见照片和未配对视频，代价可控；若基准显示它慢，再改成按同目录配对）；`mark_missing_files` 不在增量路径里跑；`auto_collection_service.mark_dirty()`、`auto_tag_service.start_if_pending()` 逻辑不变。
4. `ScanStatus`：增量扫描时 `total` 用本次路径数，`added/updated/skipped/failed` 照常累加；`finished_at` 不变（前端轮询 `/api/scan` 的语义不变）。

*第二期（可选）：细化删除 / 改名*
- 监听 `EventKind::Remove` 与 `Modify(Name(_))`：Remove → 标记缺失 + 清理 Live 配对；Rename → 视为「旧路径缺失 + 新路径入库」。需在 Windows / macOS 上分别验证 notify 事件序列后再放开。

**验收**
- 单元 / 集成测试：临时库放入 N 个文件 → 调用增量入口处理 1 个新文件 → 断言只处理 1 个、数据库新增 1 条、`ScanStatus` 数字正确；删除文件后再次增量 / 全量结果一致；`cargo test` 全绿。
- 手动基准（配合 C3）：1 万文件库新增 1 张图，扫描耗时从全量 O(N) 降到只处理 1 个文件（预期 < 100ms 级 + 图片缩略图时间）。
- 不依赖真实 `notify` 行为即可测核心逻辑（直接调 `ensure_incremental_soon`）；notify 路径过滤用单测覆盖（`relevant_paths` 纯函数化）。

**风险**
- 跨平台事件差异（Windows 的 `ReadDirectoryChangesW`、macOS FSEvents）；第一期把删除 / 改名 / 溢出事件都回退全量，风险可控。
- 并发：增量与全量不能同时跑（复用现有 `running` 状态机）；扫描中到来的路径要并入 `pending_paths` 而不是置一个 bool 后丢弃路径。

**涉及文件**：`src/service/watcher.rs`、`src/service/scanner/mod.rs`、`scan.rs`、`pairing.rs`、`src/api/scan.rs`（保持全量入口）

---

### C2. 响应式缩略图档位（P1 / M / 中风险）

**现状**
- `src/service/thumbnail.rs:32` `THUMB_MAX_EDGE = 480`：所有缩略图只有 480px 一个尺寸。
- `src/api/media.rs:114` `thumb()`：返回 `row.thumb_path` 对应文件，带 ETag + `Cache-Control: private, max-age=86400`（`:129`）。
- 前端 `web/src/components/MediaCard.tsx:202` 直接用 `thumb_url` 铺自适应网格；`layoutFor` 桌面单格可达 300px+（`web/src/pages/timeline/layout.ts`），在 2x / 3x 屏上 480px 会偏糊；`web/src/pages/TvPage.tsx:128,162,186` 的 backdrop / 视频 poster 也用 480px（TV 主画面用的是 `/view` → 4K 代理，不受影响）。
- 列表首屏 / 快速滚动时，小格也拉 480px，移动网络下流量偏大。

**方案**
- 后端：
  - `/api/media/{id}/thumb?w=320|640|1280`：白名单档位（未知值回落到默认 480，保持旧行为）；按档位生成到 `data/thumbs/{id}@w{w}.jpg`（懒生成：首次请求时解码原图缩放，复用 `ThumbnailService` 的并发信号量 / 宽高限制 / 单飞去重）；按档位各自返回 ETag + `private, max-age=86400`；不修改现有 `thumb_path` 列（默认 480 仍存原路径，新档位按命名约定存在即用）。
  - 扫描时仍只生成 480 档，避免扫描时间与磁盘暴涨；大档位只在真正被请求时生成。
  - `data/thumbs` 下档位文件纳入健康统计（可选）。
- 前端：
  - 新增工具函数（如 `web/src/api/media.ts` 或 `format.ts`）：`thumbUrl(item, w)` 在 `thumb_url` 后拼 `?w=`；
  - `MediaCard` 的 `<img>` 加 `srcSet` + `sizes`（按 `cell` / 列数传入档位：小格 320 / 中 640 / 大 1280，或 `srcSet` 三档交给浏览器选）；
  - `TvPage` 的 poster / backdrop 用 `w=1280`。
- 兼容性：旧客户端 / 旧缓存继续请求无参数 URL 得到 480 档；`MediaItem.thumb_url` 字段不变。

**验收**
- 新增单测：档位白名单解析 + 路径规则；集成测试：请求 `?w=640` 返回更大尺寸 JPEG 且 ETag 独立；无参数仍为 480。
- 浏览器 DevTools 验证大屏 2x 设备命中 640/1280。

**风险**：磁盘占用与 CPU（首次生成）；限制档位数量、懒生成、复用并发预算即可控制。需在 `docs/CONFIGURATION.md` 更新 `/thumb` 参数说明。

**涉及文件**：`src/service/thumbnail.rs`、`src/api/media.rs`、`web/src/components/MediaCard.tsx`、`web/src/pages/TvPage.tsx`、`web/src/pages/timeline/layout.ts`（尺寸估算）、文档

---

### C3. 大库基准与查询计划回归（P1 / M / 低风险）

**现状**
- 无任何性能基准；`ROADMAP.md` 列了「10 万级媒体基准」。
- 高频查询集中在 `src/repository/media/queries.rs:72` `list_stream`（混合流，游标分页）、`archive_counts`（归档统计）、`on_this_day_years`（那年今日）、`latest`、`neighbors`、`paths_created_between`；`src/repository/post.rs` 的帖子流 / FTS 搜索；`src/service/home.rs` 的并行聚合；索引在 `migrations/0009_perf_indexes.sql`、`0012_perf_indexes.sql`。
- 排序键统一 `(taken_at, id)` / `(sort_ts, id)`，浏览查询带 `visible_media_condition` 与 `NOT IN hidden_media`。

**方案**
1. 新增 `examples/bench_queries.rs`（`cargo run --release --example bench_queries -- 100000`）：
   - 创建临时 SQLite（跑真实 `migrations/`）→ 事务内批量插入 N 条合成媒体（多目录、跨年份、带 `taken_local_md/year`）与若干帖子；
   - 计时：`list_stream`（首屏 / 翻页 ×2 / 带 `exclude_viewer`）、`list_page`、`archive_counts`、`on_this_day_years`、`latest`、`neighbors`、`paths_created_between`、FTS 搜索 + 短词 LIKE、`HomeService::overview`；
   - 输出表格（P50 / P95 / 条数），结果可保存为基线文本。
2. 一次性 `EXPLAIN QUERY PLAN` 清单（脚本或文档附录）：确认上述 SQL 命中 `0009/0012` 的索引；有 `SCAN TABLE` 的查清楚是合理全表（如 `archive_counts` 聚合）还是缺索引。
3. 可加一个 `#[ignore]` 的 1 万条冒烟用例供本地回归；CI 不跑大库。

**验收**
- 产出 1 万 / 5 万 / 20 万三档耗时基线；如有不合理查询计划，当场给出修复（新索引 migration 或改 SQL）。
- 基线写入 `docs/` 或 commit message，后续性能改动可复用脚本对比。

**涉及文件**：新增 `examples/bench_queries.rs`（可选新增 `migrations/0013_*.sql`）、文档

---

### C4. 前端首屏样式体积（P2 / M / 中高风险）

**现状**
- 构建产物 `web/dist/assets/index-*.css`：**398 KB 原始 / 67.7 KB gzip**（包含 `orbit.css` 1.1 万行在内的全部样式），首屏阻塞渲染。
- JS 已做分组与路由懒加载（`vite.config.ts` 的 codeSplitting：react 257KB / motion 156KB / index 118KB / admin 76KB 等，gzip 后分别在 82/55/34/20 KB 左右）；静态资源已启用 br/gzip 压缩（`src/http/router.rs` `CompressionLayer`）。

**方案（低风险优先，必须先有 B3 截图回归兜底）**
1. 先测量：用 Chrome DevTools Coverage 或 Playwright 统计 `/` 首屏实际使用的 CSS 比例，确认是否值得拆。
2. 只拆「明确非首屏且类名独立」的部分：`/admin`（`styles/admin.css` 与 `orbit.css` 17/24 节等后台专属段）、`/tv`（`styles-appletv.css` 等 TV 专属段）、`/upload` 专属段。按路由 lazy 加载对应 CSS（在对应页面组件里 `import`）。
3. `orbit.css` 的全局变量与覆盖层保持首屏加载；**不要**一次性重排 `orbit.css`（覆盖层相互耦合）。
4. 验收方式：E2E 截图对比（首页深/浅、详情、TV、上传、后台）无视觉差异；首页 CSS gzip 体积下降 ≥ 30% 才值得保留。
5. 可选低成本项：`font-display: swap` / 首屏字体子集检查；首屏图片尺寸结合 C2。

**风险**：样式回归（中高）；建议放在 B3 完成之后，且单独 commit，方便回滚。

**涉及文件**：`web/src/main.tsx`、各页面组件、`web/src/styles/*.css`、`web/vite.config.ts`

---

### C5. 缓存头与条件请求矩阵审计（P2 / S / 低风险）

**现状（已有，需统一成矩阵并核对一致性）**
- 缩略图：`private, max-age=86400` + ETag（`src/api/media.rs:129`），命中 `If-None-Match` 返回 304（`:133`）。
- 原文件 / 显示代理：`serve_file` 同样 ETag + `private, max-age=86400`，支持 304 / 200 / 206 / 416（`src/api/media.rs:320`）。
- 代理 URL 带 `pv=` 版本参数防旧缓存（`src/service/proxy/mod.rs` 版本说明）。
- 静态前端资源：ETag / 304（`src/http/router.rs:367`）。
- 上传 / 需要实时的接口：`no-store`（`src/api/media.rs:247` 等）。

**方案**
- 画一张表（端点 × Cache-Control × ETag × Range × 304），逐个核对并修正不一致（例如 `/file` 的 `max-age=86400` 在文件被替换时是否应配合 ETag 立即失效——ETag 用 len+mtime，替换后自然变化；但 `max-age` 期间浏览器可能不校验，确认可接受或改 `no-cache`）。
- 把结论写进 `docs/CONFIGURATION.md` 的 API 摘要，做成后续修改的约定。

**验收**：矩阵表完成；所有差异有明确理由或已修正；集成测试补对应断言（可并入 B4）。

**涉及文件**：`src/api/media.rs`、`src/http/router.rs`、`docs/CONFIGURATION.md`、`tests/api/`

---

### C6. 运行期可观测性补充（P3 / S / 低风险）

- `GET /api/health` 目前返回扫描状态、代理活跃数、口令开关等；可增加：数据库文件大小、`-wal` / `-shm` 大小、`data/` 各子目录占用（已有部分在后台 `health()`）、上次扫描时间。
- 后台「数据」页展示 DB 体积与 `integrity_check` 结果（ROADMAP 已列）。
- 可选：轻量 `/metrics`（Prometheus 文本格式手写，不引入依赖）。
- 验收：数据页可见；`/api/health` 字段向后兼容（只增不改）。

---

## D. 需要你拍板的决策点

1. **Release 发布策略**：tag 是否用 `v*`？首发平台只做 Windows + Linux，还是同时加 macOS？Release 直接公开还是先 Draft？是否顺带推 Docker 镜像到 GHCR？
2. **Biome 首次格式化**：接受一次性大 diff（单独 commit），还是只启用 lint、暂不改存量格式？
3. **E2E 位置与耗时**：Playwright 放在 `web/e2e` 并让 ubuntu job 多跑 2–4 分钟，还是独立 workflow？是否需要把 B3 提前到 B2 之前（C4 的视觉对比依赖它）？
4. **增量扫描一期范围**：删除 / 改名先回退全量（推荐，风险低），还是要求一次做全？Live Photo 配对在增量下允许先保留全局调用吗？
5. **缩略图档位**：档位定为 `320 / 640 / 1280` 还是更少（例如只加 `640` 一档）？命名用 `?w=` 还是 `?s=sm|md|lg`？
6. **CSS 拆分（C4）**：是否要做？它风险最高、依赖 E2E 截图回归，建议排在最后。
7. **依赖审计基线**：A3 添加后若立即出现已知漏洞告警，是当次一并修，还是先记录豁免再排期？

---

## E. 附：本轮核实到的关键数据

- CI：`.github/workflows/ci.yml` 单 job（ubuntu-latest，Node 24 + Rust stable，fmt/clippy/test/前端 test+build）。
- 依赖：`Cargo.toml:5` `rust-version = "1.100.1"`；`Cargo.toml:34` `tokio features=["full"]`；`Dockerfile:12` `rust:1.100-bookworm`。
- 前端测试：6 个 `.test.ts`（26 项），无 jsdom / Testing Library / Playwright。
- 构建产物：CSS 全部打成一个文件，398 KB（gzip 67.7 KB）；JS 已分组 + 路由懒加载。
- 缩略图：固定 480px（`thumbnail.rs:32`），按需生成、ETag + `private, max-age=86400`。
- 扫描：watcher 只发「有变化」信号（`watcher.rs:29`，`event_is_relevant:84`），`ensure_scan_soon`（`scanner/mod.rs:163` 附近）触发全量 `run_scan`（`scan.rs:54`）。
- 集成测试：`tests/api/` 11 文件 29 项，已覆盖上传分片、代理、Live Photo、隐藏、备份/ETag、CORS/CSRF、可信代理、口令门、自动打标、帖子、互动。
- 安全头：CSP（含 `frame-ancestors 'self'`）、`X-Content-Type-Options`、`Referrer-Policy`、`X-Frame-Options`、`Permissions-Policy` 均已设置（`src/http/router.rs:309`）。
