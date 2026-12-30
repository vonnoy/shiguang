//! 端到端集成测试（按领域拆分为 tests/api/ 下的子模块；公共辅助在 common.rs）。
//! 真实建库 → 真实扫描临时媒体目录 → 用 axum Router 发 HTTP 请求。

mod admin;
mod archive_counts;
mod auto_tag;
mod common;
mod data;
mod hidden;
mod incremental;
mod interactions;
mod media;
mod posts;
mod proxies;
mod robustness;
mod schema;
mod uploads;
mod watch;
