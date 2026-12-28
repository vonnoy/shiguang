//! 本地备份与恢复：SQLite 在线快照 + 关键数据文件打包为 `.sgbackup`，支持定时保留与导入还原。
//!
//! 归档格式：`SGBK1\n` + u32 LE 清单长度 + JSON 清单 + 依次拼接的文件原始字节。
//! 恢复采用「暂存 → 下次启动前替换」：避免在连接池打开数据库时直接覆盖文件。
//!
//! 子模块：`archive`（归档读写与安全解包）、`restore`（启动时应用恢复与旧快照清理）。

mod archive;
mod restore;

pub use restore::{apply_pending_restore, cleanup_old_pre_backups};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::config::Config;
use crate::error::AppError;
use crate::models::BackupFileInfo;

pub(super) const MAGIC: &[u8; 6] = b"SGBK1\n";
pub(super) const ARCHIVE_EXT: &str = "sgbackup";
pub(super) const RESTORE_DIR: &str = "restore-pending";
pub(super) const MAX_MANIFEST_BYTES: usize = 32 * 1024 * 1024;
/// 恢复时最多保留多少份 pre-migration / pre-restore 历史快照
pub(super) const PRE_BACKUP_KEEP: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub(super) path: String,
    pub(super) size: u64,
    pub(super) sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Manifest {
    pub(super) version: u32,
    pub(super) created_at: i64,
    pub(super) files: Vec<Entry>,
    /// 备份时数据库已应用到的最新迁移版本（0 = 空库）。
    /// 旧版本备份没有该字段（None）→ 恢复时跳过版本校验，保持向后兼容。
    #[serde(default)]
    pub(super) schema_version: Option<i64>,
}

/// 当前程序内置迁移的最高版本号。
pub(super) fn latest_migration_version() -> i64 {
    sqlx::migrate!("./migrations")
        .migrations
        .iter()
        .map(|m| m.version)
        .max()
        .unwrap_or(0)
}

/// 备份服务：在线快照、归档读写、保留策略与待恢复文件的启动应用。
pub struct BackupService {
    pub(super) config: Arc<Config>,
    pub(super) pool: SqlitePool,
}

impl BackupService {
    pub fn new(config: Arc<Config>, pool: SqlitePool) -> Self {
        Self { config, pool }
    }

    /// 立即创建一份本地备份，返回文件信息。
    pub async fn create_backup(&self) -> Result<BackupFileInfo, AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::create_backup");
        let backups = self.config.backups_dir();
        tokio::fs::create_dir_all(&backups).await?;
        let name = archive::unique_backup_name(&backups);
        let snapshot = backups.join(format!(".snapshot-{}.db", uuid::Uuid::new_v4().simple()));
        tracing::info!(backup = %name, "开始创建备份");
        let sql = format!(
            "VACUUM INTO '{}'",
            snapshot.to_string_lossy().replace('\'', "''")
        );
        if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&self.pool)
            .await
        {
            let _ = tokio::fs::remove_file(&snapshot).await;
            return Err(AppError::Internal(
                anyhow::Error::new(err).context("数据库快照失败"),
            ));
        }
        let result = self.write_archive(&backups, &name, &snapshot).await;
        let _ = tokio::fs::remove_file(&snapshot).await;
        let info = result?;
        tracing::info!(backup = %info.name, size = info.size, "备份创建完成");
        self.cleanup_old_backups().await;
        if let Ok(removed) = tokio::task::spawn_blocking({
            let config = self.config.clone();
            move || cleanup_old_pre_backups(&config)
        })
        .await
            && removed > 0
        {
            tracing::info!(count = removed, "清理超出保留份数的迁移/恢复前快照");
        }
        Ok(info)
    }

    /// 列出本地备份（新的在前）。
    pub async fn list_backups(&self) -> Result<Vec<BackupFileInfo>, AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::list_backups");
        let dir = self.config.backups_dir();
        let mut out = Vec::new();
        let Ok(mut rd) = tokio::fs::read_dir(&dir).await else {
            return Ok(out);
        };
        while let Some(entry) = rd.next_entry().await? {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(&format!(".{ARCHIVE_EXT}")) {
                continue;
            }
            let meta = match entry.metadata().await {
                Ok(m) if m.is_file() => m,
                _ => continue,
            };
            let created_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            out.push(BackupFileInfo {
                name,
                size: meta.len(),
                created_at,
            });
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.name.cmp(&a.name)));
        Ok(out)
    }

    /// 备份文件下载/恢复路径（校验文件名防止路径穿越）。
    pub fn backup_path(&self, name: &str) -> Result<PathBuf, AppError> {
        archive::validate_backup_name(name)?;
        let path = self.config.backups_dir().join(name);
        if !path.is_file() {
            return Err(AppError::NotFound);
        }
        Ok(path)
    }

    /// 删除指定本地备份。
    pub async fn delete_backup(&self, name: &str) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::delete_backup");
        archive::validate_backup_name(name)?;
        let path = self.config.backups_dir().join(name);
        if !path.is_file() {
            return Err(AppError::NotFound);
        }
        tokio::fs::remove_file(&path).await?;
        tracing::info!(backup = name, "已删除备份");
        Ok(())
    }

    /// 只保留最近 `backup_keep` 份。
    async fn cleanup_old_backups(&self) {
        let _timing_step = crate::timing::Step::new("service::backup::cleanup_old_backups");
        let keep = self.config.backup_keep.max(1);
        let Ok(list) = self.list_backups().await else {
            return;
        };
        for item in list.into_iter().skip(keep) {
            let path = self.config.backups_dir().join(&item.name);
            if tokio::fs::remove_file(&path).await.is_ok() {
                tracing::info!(backup = %item.name, "超出保留份数，删除旧备份");
            }
        }
    }

    /// 从本地备份文件暂存一份恢复内容（下次启动时生效）。
    pub async fn stage_restore_from_backup(&self, name: &str) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::stage_restore_from_backup");
        let path = self.backup_path(name)?;
        self.stage_restore_from_path(&path).await
    }

    /// 校验归档并解包到 data/restore-pending/（不覆盖正在使用的数据）。
    pub async fn stage_restore_from_path(&self, archive: &Path) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::stage_restore_from_path");
        let archive = archive.to_path_buf();
        let pending = self.config.data_dir.join(RESTORE_DIR);
        let pending_clone = pending.clone();
        let result =
            tokio::task::spawn_blocking(move || archive::extract_archive(&archive, &pending_clone))
                .await
                .map_err(|e| AppError::Internal(anyhow::anyhow!("解包备份任务异常：{e}")))?;
        if let Err(err) = result {
            let _ = tokio::fs::remove_dir_all(&pending).await;
            return Err(AppError::BadRequest(format!("备份文件无效：{err:#}")));
        }
        tracing::info!(pending = %pending.display(), "备份已暂存，重启服务后完成恢复");
        Ok(())
    }

    /// 定时备份调度：按间隔检查并在到期时自动创建，保留最近 N 份。
    pub fn spawn_scheduler(self: &Arc<Self>) -> Option<tokio::task::JoinHandle<()>> {
        if self.config.backup_interval_hours == 0 {
            tracing::debug!("自动备份已关闭（SHIGUANG_BACKUP_HOURS=0）");
            return None;
        }
        let interval_secs = self.config.backup_interval_hours.saturating_mul(3600);
        let service = Arc::clone(self);
        let handle = tokio::spawn(async move {
            // 启动后稍等一会再检查，避免与首轮扫描抢 IO
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                let due = match service.list_backups().await {
                    Ok(list) => list
                        .first()
                        .map(|b| {
                            chrono::Utc::now().timestamp() - b.created_at >= interval_secs as i64
                        })
                        .unwrap_or(true),
                    Err(_) => true,
                };
                if due {
                    match service.create_backup().await {
                        Ok(info) => tracing::info!(backup = %info.name, "自动备份完成"),
                        Err(err) => tracing::warn!(error = %err, "自动备份失败"),
                    }
                }
                tokio::time::sleep(Duration::from_secs(900)).await;
            }
        });
        Some(handle)
    }
}

/// 有尚未执行的迁移且数据库已有数据时，先做一份 SQLite 快照备份。
pub async fn backup_before_migration(config: &Config, pool: &SqlitePool) -> Result<(), AppError> {
    let _timing_step = crate::timing::Step::new("service::backup::backup_before_migration");
    let latest = latest_migration_version();
    let applied: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await
        .ok();
    let Some(applied) = applied else {
        return Ok(());
    };
    if applied <= 0 || applied >= latest {
        return Ok(());
    }
    let backups = config.backups_dir();
    tokio::fs::create_dir_all(&backups).await?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let target = backups.join(format!("pre-migration-{stamp}.db"));
    let sql = format!(
        "VACUUM INTO '{}'",
        target.to_string_lossy().replace('\'', "''")
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
    {
        Ok(_) => {
            tracing::debug!(backup = %target.display(), applied, latest, "升级迁移前已自动备份数据库")
        }
        Err(err) => tracing::warn!(error = %err, "迁移前自动备份失败（继续迁移）"),
    }
    Ok(())
}
