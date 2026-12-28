//! 启动 / 运行 / 退出流程编排（由 `main.rs` 调用）。
//!
//! [`run`] 只负责按顺序编排步骤，具体实现按阶段拆在同目录的子模块里：
//! - [`logging`]：日志初始化与过期日志清理
//! - [`lifecycle`]：加密提供者 → 配置 → 数据目录锁 → 待恢复备份 → 数据库 → 业务状态 → 路由 → HTTP 监听
//! - [`servers`]：HTTPS / HTTP3、自动备份与数据库周期维护等后台服务
//! - [`shutdown`]：退出信号与优雅退出（等待后台任务收尾 + WAL 收尾）

mod banner;
mod lifecycle;
mod logging;
mod servers;
mod shutdown;
#[cfg(test)]
mod tests;

use self::banner::print_startup_banner;
use self::lifecycle::{
    apply_pending_backup, bind_http, build_app, build_state, init_crypto, load_config,
    open_database, prepare_data_dir,
};
use self::logging::init_tracing;
use self::servers::{serve, start_extra_servers};
use self::shutdown::shutdown_gracefully;

/// 应用主流程：一步一步调用初始化 / 运行 / 退出步骤。
///
/// 每一步的返回值里有两样东西必须活到进程结束（绑定在局部变量上，不要挪进函数内部）：
/// - `_log_guard`：文件日志的非阻塞写入守卫，进程退出前负责 flush；
/// - `_instance_lock`：数据目录 `locked` 文件的独占锁，Drop 时释放。
pub async fn run() -> anyhow::Result<()> {
    let startup_started = std::time::Instant::now();
    // 日志守卫必须活到进程结束，退出前 flush 文件日志
    let _log_guard = init_tracing();
    init_crypto();
    let config = load_config()?;
    // 单实例锁必须活到进程结束，进程退出自动释放
    let _instance_lock = prepare_data_dir(&config)?;
    apply_pending_backup(&config).await;
    let pool = open_database(&config).await?;
    let (state, watcher_ok) = build_state(&config, pool).await;
    let app = build_app(&state)?;
    let listener = bind_http(&config).await?;
    let servers = start_extra_servers(&state, &config).await;
    print_startup_banner(&state, &servers, watcher_ok, startup_started.elapsed());
    let shutdown_kind = serve(app, listener).await?;
    shutdown_gracefully(&state, servers, shutdown_kind).await;
    Ok(())
}
