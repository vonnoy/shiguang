//! 拾光（shiguang）核心库。
//!
//! 分层：`api`（路由/统一响应）→ `service`（业务服务）→ `repository`（SQL）；
//! 外部工具调用在 `client`，启动时由 `state::Services` 统一装配依赖。

pub mod api;
pub mod client;
pub mod client_ip;
pub mod config;
pub mod error;
pub mod http3;
pub mod models;
pub mod repository;
pub mod router;
pub mod service;
pub mod state;
pub mod stream;
pub mod timing;
pub mod tls;
