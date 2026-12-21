//! 启动时应用待恢复备份，以及清理旧的 pre-migration / pre-restore 快照。

use std::fs;
use std::path::PathBuf;

use anyhow::Context;
use sqlx::Connection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};

use super::archive::safe_archive_path;
use super::{PRE_BACKUP_KEEP, RESTORE_DIR};
use crate::config::Config;

/// 用 SQLite 只读打开待恢复数据库并做 quick_check，确认文件可正常使用。
async fn validate_pending_db(path: &PathBuf) -> anyhow::Result<()> {
    let _timing_step = crate::timing::Step::new("service::backup::restore::validate_pending_db");
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .create_if_missing(false);
    let mut conn = SqliteConnection::connect_with(&opts)
        .await
        .context("打开待恢复数据库失败")?;
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_all(&mut conn)
        .await
        .context("校验待恢复数据库失败")?;
    // 跨版本保护：待恢复库的迁移版本不能高于当前程序内置的最高版本
    let pending_version: Option<i64> =
        sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
            .fetch_one(&mut conn)
            .await
            .ok();
    let _ = conn.close().await;
    let supported = super::latest_migration_version();
    if let Some(version) = pending_version
        && version > supported
    {
        anyhow::bail!(
            "待恢复数据库来自更新版本的拾光（数据库版本 {version}，当前程序最高支持 {supported}），请先升级程序"
        );
    }
    if rows.len() != 1 || rows[0] != "ok" {
        anyhow::bail!("待恢复数据库完整性检查未通过");
    }
    Ok(())
}

/// 启动时应用待恢复的备份（在连接数据库之前调用）。返回是否执行了恢复。
pub async fn apply_pending_restore(config: &Config) -> anyhow::Result<bool> {
    let _timing_step = crate::timing::Step::new("service::backup::restore::apply_pending_restore");
    let pending = config.data_dir.join(RESTORE_DIR);
    if !pending.join("shiguang.db").is_file() {
        if pending.exists() {
            let _ = fs::remove_dir_all(&pending);
        }
        return Ok(false);
    }
    tracing::warn!("检测到待恢复的备份，开始应用");
    // 0) 先校验待恢复数据库可用，避免替换后才发现损坏
    validate_pending_db(&pending.join("shiguang.db"))
        .await
        .context("待恢复备份校验失败，保留当前数据不变")?;

    // 1) 当前数据库先备份到 backups/pre-restore-<时间>/
    let backups = config.backups_dir();
    fs::create_dir_all(&backups).context("创建备份目录失败")?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let safety = backups.join(format!("pre-restore-{stamp}"));
    fs::create_dir_all(&safety).context("创建恢复前安全备份目录失败")?;
    for suffix in ["", "-wal", "-shm"] {
        let src = PathBuf::from(format!("{}{suffix}", config.db_path().display()));
        if src.is_file() {
            let name = format!("shiguang.db{suffix}");
            fs::copy(&src, safety.join(name)).context("备份当前数据库失败")?;
        }
    }

    // 2) 先把待恢复数据库复制到同目录临时文件，再替换正式数据库（含清理 WAL/SHM）
    let staged = config.data_dir.join(".shiguang.db.restore.tmp");
    let _ = fs::remove_file(&staged);
    fs::copy(pending.join("shiguang.db"), &staged).context("复制待恢复数据库失败")?;
    for suffix in ["", "-wal", "-shm"] {
        let path = PathBuf::from(format!("{}{suffix}", config.db_path().display()));
        if path.exists() {
            fs::remove_file(&path).context("替换数据库前删除旧文件失败")?;
        }
    }
    fs::rename(&staged, config.db_path()).context("恢复数据库失败")?;

    // 3) 还原数据目录其他文件（tls/trash/根目录文件）
    let trash_dir = config.data_dir.join("trash");
    if trash_dir.exists() {
        let _ = fs::remove_dir_all(&trash_dir);
    }
    let mut copied = 0usize;
    for entry in walkdir::WalkDir::new(&pending)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(&pending) else {
            continue;
        };
        let rel_str = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if rel_str == "shiguang.db" || !safe_archive_path(&rel_str) {
            continue;
        }
        let dst = config.data_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).context("创建恢复目标目录失败")?;
        }
        fs::copy(entry.path(), &dst).context("复制恢复文件失败")?;
        copied += 1;
    }
    fs::remove_dir_all(&pending).context("清理待恢复目录失败")?;
    tracing::info!(files = copied, "备份恢复完成（已保留恢复前数据库副本）");
    Ok(true)
}

/// 只保留最近 `PRE_BACKUP_KEEP` 份迁移前 / 恢复前快照，清理更旧的；不影响 `.sgbackup`。
/// 名称自带 `YYYYMMDD-HHMMSS` 时间戳，直接按名称倒序取最新（不依赖文件系统修改时间）。
pub fn cleanup_old_pre_backups(config: &Config) -> usize {
    let backups = config.backups_dir();
    let Ok(rd) = fs::read_dir(&backups) else {
        return 0;
    };
    let mut pre: Vec<(String, PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_migration_db = name.starts_with("pre-migration-") && name.ends_with(".db");
        let is_restore_dir = name.starts_with("pre-restore-") && entry.path().is_dir();
        if !is_migration_db && !is_restore_dir {
            continue;
        }
        pre.push((name, entry.path()));
    }
    if pre.len() <= PRE_BACKUP_KEEP {
        return 0;
    }
    // 新的在前：按名称里的时间戳排序（不依赖文件系统时间，也不让 pre-restore 前缀影响比较）
    let stamp_of = |name: &str| -> String {
        name.strip_prefix("pre-migration-")
            .or_else(|| name.strip_prefix("pre-restore-"))
            .unwrap_or(name)
            .trim_end_matches(".db")
            .to_string()
    };
    pre.sort_by(|a, b| stamp_of(&b.0).cmp(&stamp_of(&a.0)).then(b.0.cmp(&a.0)));
    let mut removed = 0usize;
    for (_, path) in pre.into_iter().skip(PRE_BACKUP_KEEP) {
        let ok = if path.is_dir() {
            fs::remove_dir_all(&path).is_ok()
        } else {
            fs::remove_file(&path).is_ok()
        };
        if ok {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WebMode;
    use crate::service::backup::BackupService;
    use sqlx::SqlitePool;
    use std::path::Path;
    use std::sync::Arc;

    fn test_cfg(root: &Path) -> Config {
        let media_dir = root.join("media");
        let data_dir = media_dir.join("data");
        std::fs::create_dir_all(data_dir.join("thumbs")).unwrap();
        Config {
            deploy_mode: crate::config::DeployMode::Public,
            bind_ip: None,
            trusted_proxies: crate::client_ip::TrustedProxies::default(),
            media_dir: std::fs::canonicalize(&media_dir).unwrap(),
            data_dir: std::fs::canonicalize(&data_dir).unwrap(),
            port: 0,
            admin_password: None,
            upload_password: None,
            viewer_password: None,
            upload_max_concurrency: 4,
            min_free_bytes: 0,
            proxy_max_bytes: 0,
            backup_interval_hours: 0,
            backup_keep: 7,
            storage_quota_bytes: 0,
            upload_rate_per_min: 0,
            write_rate_per_min: 60,
            proxy_fail_cooldown_secs: 300,
            slow_step_ms: 100,
            slow_request_ms: 500,
            cors_allow_origin: None,
            web_mode: WebMode::Embed,
            web_dir: Some(root.join("web")),
            https_port: 0,
            http3_enabled: false,
            tls_cert: None,
            tls_key: None,
            ffmpeg: None,
            ffprobe: None,
            trash_days: 30,
        }
    }

    #[tokio::test]
    async fn create_stage_and_apply_restore_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let config = test_cfg(tmp.path());
        std::fs::write(config.data_dir.join("places.json"), "[{\"name\":\"家\"}]").unwrap();
        let pool: SqlitePool = crate::repository::db::connect(&config.db_path())
            .await
            .unwrap();
        crate::repository::db::migrate(&pool).await.unwrap();
        let service = BackupService::new(Arc::new(config.clone()), pool.clone());
        let info = service.create_backup().await.unwrap();
        assert!(info.name.ends_with(".sgbackup"));
        let list = service.list_backups().await.unwrap();
        assert_eq!(list.len(), 1);
        // 暂存并应用恢复（先关闭连接池释放数据库文件）
        service.stage_restore_from_backup(&info.name).await.unwrap();
        pool.close().await;
        std::fs::remove_file(config.data_dir.join("places.json")).unwrap();
        assert!(apply_pending_restore(&config).await.unwrap());
        assert!(config.data_dir.join("places.json").is_file());
        assert!(config.db_path().is_file());
        // 数据目录下应保留恢复前数据库副本
        let backups = config.backups_dir();
        let has_pre = std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("pre-restore-"));
        assert!(has_pre);
        // 重连数据库仍可迁移
        let pool2 = crate::repository::db::connect(&config.db_path())
            .await
            .unwrap();
        crate::repository::db::migrate(&pool2).await.unwrap();
        pool2.close().await;
    }

    #[test]
    fn cleanup_keeps_latest_pre_snapshots_only() {
        let tmp = tempfile::tempdir().unwrap();
        let config = test_cfg(tmp.path());
        let backups = config.backups_dir();
        std::fs::create_dir_all(&backups).unwrap();
        for i in 0..8 {
            let path = backups.join(format!("pre-migration-2026010{i}-000000.db"));
            std::fs::write(&path, b"x").unwrap();
        }
        for i in 0..7 {
            let dir = backups.join(format!("pre-restore-2026010{i}-000000"));
            std::fs::create_dir_all(&dir).unwrap();
        }
        // .sgbackup 不应被清理
        std::fs::write(backups.join("backup-20260101-000000.sgbackup"), b"x").unwrap();
        let removed = cleanup_old_pre_backups(&config);
        assert_eq!(removed, 10);
        let remaining: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("pre-"))
            .collect();
        assert_eq!(remaining.len(), 5);
        assert!(
            remaining.iter().all(|n| n.contains("20260107")
                || n.contains("20260106")
                || n.contains("20260105"))
        );
        assert!(remaining.iter().any(|n| n.contains("20260107")));
        assert!(backups.join("backup-20260101-000000.sgbackup").is_file());
    }
}
