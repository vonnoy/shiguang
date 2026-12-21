//! 拾光（shiguang）核心库。
//!
//! 模块分组：
//! - `api`（路由 / 统一响应）→ `service`（业务服务）→ `repository`（SQL），外部工具调用在 `client`
//! - `bootstrap`：启动 / 运行 / 退出流程编排（`main.rs` 只负责调用 `bootstrap::run()`）
//! - `core`：配置 `config`、统一错误 `error`、全局状态装配 `state`
//! - `http`：路由 `router`、HTTPS / HTTP/3（`tls` / `http3`）、可信代理 IP 解析 `client_ip`
//! - `utils`：Range 解析 `stream`、请求链路耗时追踪 `timing`
//! - `models`：领域模型
//!
//! 为兼容既有调用习惯，`core` / `http` / `utils` 下的模块同时在 crate 根做了 re-export
//! （例如 `shiguang::config` 等价于 `shiguang::core::config`）。

pub mod api;
pub mod bootstrap;
pub mod client;
pub mod core;
pub mod http;
pub mod models;
pub mod repository;
pub mod service;
pub mod utils;

// 旧模块路径兼容（shiguang::config / error / state / router / http3 / tls / client_ip / stream / timing）
pub use crate::core::{config, error, state};
pub use crate::http::{client_ip, http3, router, tls};
pub use crate::utils::{stream, timing};
