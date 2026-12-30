//! 请求链路耗时追踪：实现已抽到 workspace 内部 crate [`sg_timing`]。
//!
//! 这里只做 re-export，保持全仓库既有调用 `crate::timing::Step::new("...")` /
//! `shiguang::timing::*` 不变。日志 target 为 `sg_timing`（看全部步骤：
//! `RUST_LOG=sg_timing=debug`）。Web 请求级日志（`http.request.completed` /
//! `http.request.slow`）仍由 `http::router::request_context` 输出，与步骤日志共享同一个
//! `request_id`。

pub use sg_timing::*;
