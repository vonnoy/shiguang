//! 退出信号与优雅退出：停 HTTP/3 与后台任务 → 等待扫描 / 转码收尾 → `PRAGMA optimize` + WAL 截断。

use std::time::Duration;

use super::servers::Servers;
use crate::repository;
use crate::state::AppState;

/// 退出原因：Windows 控制台关闭 / 注销 / 关机留给进程收尾的时间很短，
/// 后台任务等待窗口要相应缩短，保证 WAL checkpoint 能跑完。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShutdownKind {
    Graceful,
    ConsoleClose,
}

/// 等待进程退出信号：Unix 下监听 Ctrl+C 与 SIGTERM；Windows 下额外监听控制台关闭 / 注销 / 关机事件
/// （这些情况下返回 `ConsoleClose`，让收尾阶段缩短等待窗口）。
pub(super) async fn shutdown_signal() -> ShutdownKind {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        ShutdownKind::Graceful
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_logoff, ctrl_shutdown};
        let (mut close, mut shutdown, mut logoff) =
            match (ctrl_close(), ctrl_shutdown(), ctrl_logoff()) {
                (Ok(c), Ok(s), Ok(l)) => (c, s, l),
                _ => {
                    let _ = tokio::signal::ctrl_c().await;
                    return ShutdownKind::Graceful;
                }
            };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => ShutdownKind::Graceful,
            _ = close.recv() => ShutdownKind::ConsoleClose,
            _ = shutdown.recv() => ShutdownKind::ConsoleClose,
            _ = logoff.recv() => ShutdownKind::ConsoleClose,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = tokio::signal::ctrl_c().await;
        ShutdownKind::Graceful
    }
}

/// 优雅退出：停 HTTP/3 与后台任务 → 等待扫描 / 转码收尾 → `PRAGMA optimize` + WAL 截断。
///
/// 最后两步很关键：`optimize` 刷新查询规划器统计信息，`checkpoint(TRUNCATE)` 把 WAL 合并回主库
/// 并截断 -wal 文件，避免下次启动时 SQLite 要先回放很大的 WAL。
pub(super) async fn shutdown_gracefully(state: &AppState, servers: Servers, kind: ShutdownKind) {
    if let Some(tx) = servers.h3_shutdown {
        let _ = tx.send(());
        // 给 QUIC 连接一点时间发 CONNECTION_CLOSE，再 abort 其余任务
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    for handle in &servers.handles {
        handle.abort();
    }
    tracing::info!("收到退出信号，等待后台任务收尾…");
    // 关闭控制台窗口时系统只给几秒宽限：缩短等待后台任务的时间，把时间留给 WAL 收尾
    let idle_wait = if kind == ShutdownKind::ConsoleClose {
        Duration::from_millis(800)
    } else {
        Duration::from_secs(5)
    };
    wait_background_idle(state, idle_wait).await;
    repository::db::optimize(&state.pool).await;
    repository::db::checkpoint(&state.pool).await;
    tracing::info!("已退出");
}

/// 退出前最多等待一段时间，让扫描 / 自动打标 / 代理转码任务自然结束。
/// 超时也不强杀细节：这些任务本身支持下次启动断点续跑。
async fn wait_background_idle(state: &AppState, timeout: Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let busy = state.services.scanner.snapshot().running
            || state.services.auto_tag.snapshot().running
            || state.services.proxy.active_count() > 0;
        if !busy {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            tracing::warn!("后台任务仍在运行，进程退出后下次启动将断点续跑");
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
