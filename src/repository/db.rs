//! SQLite 连接池与迁移。

use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

/// 打开（不存在则创建）SQLite 数据库。
/// WAL 模式：扫描写库的同时，浏览者读接口不会被阻塞。
pub async fn connect(db_path: &Path) -> anyhow::Result<SqlitePool> {
    let _timing_step = crate::timing::Step::new("repository::db::connect");
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        // 性能调优：内存页缓存约 16MB、mmap 256MB、临时表放内存；WAL 文件过大时自动截断
        .pragma("cache_size", "-16000")
        .pragma("mmap_size", "268435456")
        .pragma("temp_store", "MEMORY")
        .pragma("journal_size_limit", "67108864");

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .with_context(|| format!("连接数据库失败：{}", db_path.display()))?;
    Ok(pool)
}

/// 跑 migrations/ 下所有还没执行过的 SQL（sqlx 会记录在 _sqlx_migrations 表里，可重复调用）。
pub async fn migrate(pool: &SqlitePool) -> anyhow::Result<()> {
    let _timing_step = crate::timing::Step::new("repository::db::migrate");
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .context("执行数据库迁移失败")?;
    Ok(())
}

/// 快速数据库完整性检查（启动时调用）。
pub async fn quick_check(pool: &SqlitePool) -> anyhow::Result<bool> {
    let _timing_step = crate::timing::Step::new("repository::db::quick_check");
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_all(pool)
        .await
        .context("执行数据库完整性检查失败")?;
    Ok(rows.len() == 1 && rows[0] == "ok")
}

/// 退出时执行 PRAGMA optimize，让查询规划器统计信息保持最新。
pub async fn optimize(pool: &SqlitePool) {
    let _timing_step = crate::timing::Step::new("repository::db::optimize");
    if let Err(err) = sqlx::query("PRAGMA optimize").execute(pool).await {
        tracing::debug!("PRAGMA optimize 失败：{err}");
    }
}

/// 退出时把 WAL 合并回主库并截断，避免残留较大的 -wal 文件。
pub async fn checkpoint(pool: &SqlitePool) {
    let _timing_step = crate::timing::Step::new("repository::db::checkpoint");
    if let Err(err) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(pool)
        .await
    {
        tracing::debug!("PRAGMA wal_checkpoint 失败：{err}");
    }
}

/// 长时间运行时的周期性轻度维护：每 12 小时刷新一次查询规划器统计（PRAGMA optimize），
/// 并做一次 PASSIVE WAL checkpoint（不阻塞读写）。进程退出时仍会做完整维护。
pub fn spawn_maintenance(pool: SqlitePool) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(12 * 3600));
        interval.tick().await; // 跳过启动时的立即 tick
        loop {
            interval.tick().await;
            optimize(&pool).await;
            if let Err(err) = sqlx::query("PRAGMA wal_checkpoint(PASSIVE)")
                .execute(&pool)
                .await
            {
                tracing::debug!("定期 WAL checkpoint 失败：{err}");
            }
        }
    })
}
