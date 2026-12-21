//! 拾光（shiguang）程序入口。
//!
//! 启动顺序：读配置 → 初始化日志 → 打开 SQLite 并跑迁移 → 启动后台扫描（断点续跑）
//! → 装配路由（/api + 前端静态资源 + SPA fallback）→ 监听 HTTP（可选 HTTPS / HTTP3）。

use std::fs::OpenOptions;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

use shiguang::config::{Config, WebMode};
use shiguang::service::backup::{apply_pending_restore, cleanup_old_pre_backups};
use shiguang::state::AppState;
use shiguang::{http3, repository, router, tls};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _log_guard = init_tracing();
    tls::init_crypto_provider();

    let config = Config::from_env().context("读取配置失败")?;
    tracing::info!(
        media_dir = %config.media_dir.display(),
        data_dir = %config.data_dir.display(),
        deploy_mode = config.deploy_mode.as_str(),
        bind_ip = %config.bind_ip(),
        "配置加载完成"
    );
    if config.deploy_mode == shiguang::config::DeployMode::Intranet {
        tracing::warn!(
            "内网部署模式（intranet）：后台、上传、触发扫描均免口令，已关闭 IP 限流；请勿把端口直接暴露到公网"
        );
    }
    if config.deploy_mode == shiguang::config::DeployMode::Public {
        if config.bind_ip().is_unspecified() && config.https_port == 0 {
            tracing::warn!(
                "对外部署（public）监听在所有网卡的明文 HTTP {} 端口上：口令与 Cookie 会明文传输；建议设置 SHIGUANG_BIND=127.0.0.1 并置于 HTTPS 反向代理之后",
                config.port
            );
        }
        if config.bind_ip().is_unspecified() && !config.trusted_proxies.is_empty() {
            tracing::warn!(
                "检测到 SHIGUANG_TRUST_PROXY，但请求仍需经过可信代理转发才会采信 X-Forwarded-*"
            );
        }
        tracing::info!(
            viewer_gate = if config.viewer_password.is_some() {
                "已开启（浏览端需要访问口令）"
            } else {
                "未开启（浏览端公开，可设置 SHIGUANG_VIEWER_PASSWORD 开启）"
            },
            "浏览端访问控制"
        );
    }
    match config.web_mode {
        WebMode::Embed => tracing::info!("前端资源模式：embed（已编译进可执行文件）"),
        WebMode::Static => tracing::info!(
            dir = %config
                .web_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            "前端资源模式：static（运行时读取磁盘目录，改前端无需重编译 Rust）"
        ),
    }
    let ffmpeg_desc = config
        .ffmpeg
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "未找到（视频不会有缩略图/时长；安装 ffmpeg 后重启即可）".to_string());
    tracing::info!(ffmpeg = %ffmpeg_desc, "外部工具");

    // 单实例文件锁：避免两个进程同时写同一个 SQLite / 媒体目录
    let _instance_lock = acquire_instance_lock(&config.data_dir)?;
    validate_data_dir(&config.data_dir)?;

    // 若上次管理员导入了备份，在打开数据库前完成替换
    match apply_pending_restore(&config)
        .await
        .context("应用待恢复备份失败")
    {
        Ok(true) => tracing::info!("已应用待恢复备份"),
        Ok(false) => {}
        Err(err) => tracing::error!(error = %format!("{err:#}"), "应用待恢复备份失败"),
    }
    // 清理超出保留份数的迁移前/恢复前快照（不影响 .sgbackup 备份）
    let cleaned_pre = cleanup_old_pre_backups(&config);
    if cleaned_pre > 0 {
        tracing::info!(count = cleaned_pre, "清理旧的迁移/恢复前快照");
    }

    let pool = repository::db::connect(&config.db_path())
        .await
        .context("打开数据库失败")?;
    // 启动完整性检查：数据库损坏时直接中止，避免继续写入让问题扩大
    match repository::db::quick_check(&pool).await {
        Ok(true) => tracing::info!("数据库完整性检查通过"),
        Ok(false) => {
            anyhow::bail!(
                "数据库完整性检查未通过（PRAGMA quick_check 返回异常）。请先备份 data/ 目录，再从 data/backups/ 恢复或排查磁盘问题"
            );
        }
        Err(err) => {
            anyhow::bail!(
                "数据库完整性检查失败：{err:#}。请检查 data/ 目录权限与磁盘状态，必要时从 data/backups/ 恢复"
            );
        }
    }
    // 有挂起迁移时先备份数据库
    if let Err(err) = shiguang::service::backup::backup_before_migration(&config, &pool).await {
        tracing::warn!(error = %err, "迁移前备份失败");
    }
    repository::db::migrate(&pool)
        .await
        .context("数据库迁移失败")?;

    let state = AppState::new(Arc::new(config.clone()), pool);
    state
        .services
        .upload
        .cleanup_stale_partials(Duration::from_secs(24 * 3600))
        .await;
    state.services.scanner.try_start();
    if let Err(err) = state.services.watcher.spawn() {
        tracing::warn!("文件监听启动失败（不影响手动扫描 POST /api/scan）：{err:#}");
    }
    state.services.trash.spawn_trash_janitor();
    state.services.proxy.enforce_cache_limit().await;

    let app = router::build_router(state.clone())?;
    let addr = config.bind_addr();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("端口 {addr} 绑定失败"))?;
    let bind_ip = config.bind_ip();
    if bind_ip.is_unspecified() {
        tracing::info!(
            "拾光已启动：http://127.0.0.1:{}/ （绑定 {bind_ip}，局域网用本机 IP 访问）",
            config.port
        );
    } else {
        tracing::info!("拾光已启动：http://{bind_ip}:{}/", config.port);
    }

    let (mut background_handles, h3_shutdown) = start_https(&state, &config).await;
    if let Some(handle) = state.services.backup.spawn_scheduler() {
        background_handles.push(handle);
    }
    background_handles.push(repository::db::spawn_maintenance(state.pool.clone()));

    let (shutdown_kind_tx, mut shutdown_kind_rx) = tokio::sync::oneshot::channel();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let kind = shutdown_signal().await;
        let _ = shutdown_kind_tx.send(kind);
    })
    .await?;
    if let Some(tx) = h3_shutdown {
        let _ = tx.send(());
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    for handle in &background_handles {
        handle.abort();
    }
    let shutdown_kind = shutdown_kind_rx
        .try_recv()
        .unwrap_or(ShutdownKind::Graceful);
    tracing::info!("收到退出信号，等待后台任务收尾…");
    // 关闭控制台窗口时系统只给几秒宽限：缩短等待后台任务的时间，把时间留给 WAL 收尾
    let idle_wait = if shutdown_kind == ShutdownKind::ConsoleClose {
        Duration::from_millis(800)
    } else {
        Duration::from_secs(5)
    };
    wait_background_idle(&state, idle_wait).await;
    repository::db::optimize(&state.pool).await;
    repository::db::checkpoint(&state.pool).await;
    tracing::info!("已退出");
    Ok(())
}

/// 数据目录写权限检查（创建并删除探针文件）。
fn validate_data_dir(dir: &std::path::Path) -> anyhow::Result<()> {
    let probe = dir.join(".write-test");
    std::fs::write(&probe, b"ok").with_context(|| format!("数据目录不可写：{}", dir.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// 对数据目录下的 locked 文件加独占锁；进程退出时自动释放。
fn acquire_instance_lock(dir: &std::path::Path) -> anyhow::Result<std::fs::File> {
    let path = dir.join("locked");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("打开实例锁文件失败：{}", path.display()))?;
    file.try_lock().map_err(|e| {
        anyhow::anyhow!(
            "已有另一个拾光实例在使用数据目录 {}（锁文件 {}）：{e:?}",
            dir.display(),
            path.display()
        )
    })?;
    Ok(file)
}

/// 启动 HTTPS（TCP：HTTP/1.1 + HTTP/2）与 HTTP/3（UDP）。失败只记录警告，不影响原 HTTP 服务。
async fn start_https(
    state: &AppState,
    config: &Config,
) -> (
    Vec<tokio::task::JoinHandle<()>>,
    Option<tokio::sync::oneshot::Sender<()>>,
) {
    let mut handles = Vec::new();
    if config.https_port == 0 {
        return (handles, None);
    }
    let tls_identity = match tls::load_or_generate(config) {
        Ok(identity) => identity,
        Err(err) => {
            tracing::warn!(error = %format!("{err:#}"), "TLS 证书准备失败，HTTPS / HTTP/3 未启动");
            return (handles, None);
        }
    };
    tracing::info!(source = %tls_identity.source, "TLS 证书已加载");

    let https_app = match router::build_https_router(state.clone(), config.https_port) {
        Ok(app) => app,
        Err(err) => {
            tracing::warn!(error = %format!("{err:#}"), "构造 HTTPS 路由失败");
            return (handles, None);
        }
    };
    let h3_app = https_app.clone();

    let rustls_config = match axum_server::tls_rustls::RustlsConfig::from_pem(
        tls_identity.cert_pem.clone().into_bytes(),
        tls_identity.key_pem.clone().into_bytes(),
    )
    .await
    {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!(error = %err, "加载 HTTPS TLS 配置失败");
            return (handles, None);
        }
    };

    let https_addr = config.https_bind_addr();
    let https_server = axum_server::bind_rustls(https_addr, rustls_config);
    let https_handle = tokio::spawn(async move {
        if let Err(err) = https_server
            .serve(https_app.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await
        {
            tracing::error!(error = %err, "HTTPS 服务异常退出");
        }
    });
    handles.push(https_handle);
    tracing::info!(
        port = config.https_port,
        "HTTPS (HTTP/1.1 + HTTP/2) 已启动：https://127.0.0.1:{}/",
        config.https_port
    );

    let mut h3_shutdown = None;
    if config.http3_enabled {
        let (tx, rx) = tokio::sync::oneshot::channel();
        match http3::spawn(
            h3_app,
            https_addr,
            &tls_identity.cert_pem,
            &tls_identity.key_pem,
            rx,
        ) {
            Ok((local, handle)) => {
                h3_shutdown = Some(tx);
                handles.push(handle);
                tracing::info!(%local, port = config.https_port, "HTTP/3 (QUIC) 已启动，Alt-Svc 已开启");
            }
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "HTTP/3 启动失败，HTTPS 仍可用");
            }
        }
    }
    (handles, h3_shutdown)
}

/// 退出前最多等待一段时间，让扫描 / 自动打标 / 代理转码任务自然结束。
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

/// 初始化日志：SHIGUANG_LOG_FORMAT=json|text，SHIGUANG_LOG_FILE 开启按天滚动文件日志，
/// SHIGUANG_LOG_KEEP_DAYS 自动清理超过保留天数的旧日志（默认 30，0=不清理）。
fn init_tracing() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("shiguang=info,tower_http=warn"));
    let json = std::env::var("SHIGUANG_LOG_FORMAT")
        .map(|v| v.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    let log_file = std::env::var("SHIGUANG_LOG_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(path) = log_file {
        let path = std::path::PathBuf::from(path);
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("shiguang")
            .to_string();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            eprintln!("创建日志目录失败（仅输出到控制台）：{err}");
        } else {
            let keep_days = std::env::var("SHIGUANG_LOG_KEEP_DAYS")
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(30);
            let removed =
                cleanup_old_logs(&dir, &stem, keep_days, chrono::Local::now().date_naive());
            if removed > 0 {
                eprintln!("清理过期日志 {removed} 个（保留 {keep_days} 天）");
            }
            let appender = tracing_appender::rolling::daily(&dir, &stem);
            let (writer, guard) = tracing_appender::non_blocking(appender);
            if json {
                tracing_subscriber::registry()
                    .with(filter)
                    .with(fmt::layer().json())
                    .with(fmt::layer().json().with_writer(writer))
                    .init();
            } else {
                tracing_subscriber::registry()
                    .with(filter)
                    .with(fmt::layer())
                    .with(fmt::layer().with_writer(writer))
                    .init();
            }
            return Some(guard);
        }
    }
    if json {
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().json())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer())
            .init();
    }
    None
}

/// 退出原因：Windows 控制台关闭 / 注销 / 关机留给进程收尾的时间很短，
/// 后台任务等待窗口要相应缩短，保证 WAL checkpoint 能跑完。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShutdownKind {
    Graceful,
    ConsoleClose,
}

async fn shutdown_signal() -> ShutdownKind {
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

/// 清理按天滚动的旧日志文件：只删除形如 `{stem}.YYYY-MM-DD` 且日期早于保留天数的普通文件。
fn cleanup_old_logs(
    dir: &std::path::Path,
    stem: &str,
    keep_days: u64,
    today: chrono::NaiveDate,
) -> usize {
    if keep_days == 0 {
        return 0;
    }
    let cutoff = today - chrono::Duration::days(keep_days as i64);
    let prefix = format!("{stem}.");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(date_part) = name.strip_prefix(&prefix) else {
            continue;
        };
        if date_part.len() != 10 {
            continue;
        }
        let Ok(date) = chrono::NaiveDate::parse_from_str(date_part, "%Y-%m-%d") else {
            continue;
        };
        if date < cutoff
            && entry.file_type().map(|t| t.is_file()).unwrap_or(false)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_old_logs_removes_only_expired_rotated_files() {
        let dir = tempfile::tempdir().unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        for name in [
            "shiguang.2026-11-01",
            "shiguang.2026-11-20",
            "shiguang.2026-12-18",
            "shiguang.2026-12-19",
            "other.2026-11-01",
            "shiguang.keepme",
        ] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        // 保留 30 天：早于 2026-11-19 的删除
        let removed = cleanup_old_logs(dir.path(), "shiguang", 30, today);
        assert_eq!(removed, 1);
        assert!(!dir.path().join("shiguang.2026-11-01").exists());
        assert!(dir.path().join("shiguang.2026-11-20").exists());
        assert!(dir.path().join("shiguang.2026-12-19").exists());
        assert!(dir.path().join("other.2026-11-01").exists());
        assert!(dir.path().join("shiguang.keepme").exists());
        // 0 = 不清理
        assert_eq!(cleanup_old_logs(dir.path(), "shiguang", 0, today), 0);
        assert!(dir.path().join("shiguang.2026-11-20").exists());
    }
}
