//! 启动期生命周期步骤：加密提供者 → 配置 → 数据目录锁 → 待恢复备份 → 数据库 → 业务状态 → 路由 → HTTP 监听。
//!
//! 这里每个函数对应 `bootstrap::run()` 里的一个步骤；失败信息都尽量带上是哪个环节、该怎么处理。

use std::fs::OpenOptions;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use sqlx::SqlitePool;
use tokio::net::TcpListener;

use crate::config::{Config, DeployMode, WebMode};
use crate::service::backup::{apply_pending_restore, cleanup_old_pre_backups};
use crate::state::AppState;
use crate::{repository, router, tls};

/// 初始化 TLS / HTTP3 需要的加密提供者（ring，全局只需一次，重复调用无害）。
pub(super) fn init_crypto() {
    tls::init_crypto_provider();
}

/// 读取环境变量配置并打印关键启动信息 / 风险提示。
///
/// 配置非法（如 public 模式没设够长的后台口令）时在这里直接失败退出，不进入后续步骤。
pub(super) fn load_config() -> anyhow::Result<Config> {
    let config = Config::from_env().context("读取配置失败")?;
    log_config_summary(&config);
    Ok(config)
}

/// 把「用户最该知道」的启动配置写进日志，并对危险组合给出警告：
/// intranet 免密暴露公网、public 明文监听所有网卡、只配了可信代理但没走代理等。
fn log_config_summary(config: &Config) {
    tracing::info!(
        media_dir = %config.media_dir.display(),
        data_dir = %config.data_dir.display(),
        deploy_mode = config.deploy_mode.as_str(),
        bind_ip = %config.bind_ip(),
        "配置加载完成"
    );
    if config.deploy_mode == DeployMode::Intranet {
        tracing::warn!(
            "内网部署模式（intranet）：后台、上传、触发扫描均免口令，已关闭 IP 限流；请勿把端口直接暴露到公网"
        );
    }
    if config.deploy_mode == DeployMode::Public {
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
}

/// 准备数据目录：加单实例独占锁 + 检查写权限。
/// 返回的锁文件句柄必须由调用方持有到进程结束（Drop 时释放锁）。
pub(super) fn prepare_data_dir(config: &Config) -> anyhow::Result<std::fs::File> {
    let lock = acquire_instance_lock(&config.data_dir)?;
    validate_data_dir(&config.data_dir)?;
    Ok(lock)
}

/// 数据目录写权限检查（创建并删除探针文件）。
/// 比「目录是否存在」更可靠：只读挂载 / 权限不对时能在这里尽早报出来。
fn validate_data_dir(dir: &Path) -> anyhow::Result<()> {
    let probe = dir.join(".write-test");
    std::fs::write(&probe, b"ok").with_context(|| format!("数据目录不可写：{}", dir.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// 对数据目录下的 `locked` 文件加独占锁（`File::try_lock`），防止两个实例同时写同一个库；
/// 进程退出时操作系统自动释放，所以崩溃遗留的锁文件不会阻塞下次启动。
fn acquire_instance_lock(dir: &Path) -> anyhow::Result<std::fs::File> {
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

/// 若上次管理员导入了备份，在打开数据库前完成替换；并清理超出保留份数的旧快照。
///
/// 失败只记错误日志不中止启动：备份恢复失败时原数据仍在，服务可以照常运行。
pub(super) async fn apply_pending_backup(config: &Config) {
    match apply_pending_restore(config)
        .await
        .context("应用待恢复备份失败")
    {
        Ok(true) => tracing::info!("已应用待恢复备份"),
        Ok(false) => {}
        Err(err) => tracing::error!(error = %format!("{err:#}"), "应用待恢复备份失败"),
    }
    let cleaned_pre = cleanup_old_pre_backups(config);
    if cleaned_pre > 0 {
        tracing::info!(count = cleaned_pre, "清理旧的迁移/恢复前快照");
    }
}

/// 打开数据库：连接 → 完整性检查 → 迁移前快照 → 执行迁移。
///
/// 顺序不能换：完整性检查（quick_check）必须在迁移前跑，库已损坏时直接中止，
/// 避免继续写入让问题扩大；迁移前先备份，迁移脚本出问题时还能回退。
pub(super) async fn open_database(config: &Config) -> anyhow::Result<SqlitePool> {
    let pool = repository::db::connect(&config.db_path())
        .await
        .context("打开数据库失败")?;
    check_database(&pool).await?;
    if let Err(err) = crate::service::backup::backup_before_migration(config, &pool).await {
        tracing::warn!(error = %err, "迁移前备份失败");
    }
    repository::db::migrate(&pool)
        .await
        .context("数据库迁移失败")?;
    Ok(pool)
}

/// 启动完整性检查：数据库损坏时直接中止，避免继续写入让问题扩大。
async fn check_database(pool: &SqlitePool) -> anyhow::Result<()> {
    match repository::db::quick_check(pool).await {
        Ok(true) => {
            tracing::info!("数据库完整性检查通过");
            Ok(())
        }
        Ok(false) => anyhow::bail!(
            "数据库完整性检查未通过（PRAGMA quick_check 返回异常）。请先备份 data/ 目录，再从 data/backups/ 恢复或排查磁盘问题"
        ),
        Err(err) => anyhow::bail!(
            "数据库完整性检查失败：{err:#}。请检查 data/ 目录权限与磁盘状态，必要时从 data/backups/ 恢复"
        ),
    }
}

/// 装配全部业务服务（`AppState::new` 里的 Composition Root），并启动启动期的后台任务：
/// 残留分片清理、首次扫描、文件监听、回收站定期清理、代理缓存限额。
pub(super) async fn build_state(config: &Config, pool: SqlitePool) -> AppState {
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
    state
}

/// 装配 HTTP 路由（/api + 静态前端 + SPA fallback + 安全头 / 压缩 / 追踪中间件）。
pub(super) fn build_app(state: &AppState) -> anyhow::Result<Router> {
    router::build_router(state.clone()).context("构造路由失败")
}

/// 绑定并监听 HTTP 端口，打印访问地址。
/// 绑定失败（端口被占用 / 无权限）直接中止启动。
pub(super) async fn bind_http(config: &Config) -> anyhow::Result<TcpListener> {
    let addr = config.bind_addr();
    let listener = TcpListener::bind(addr)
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
    Ok(listener)
}
