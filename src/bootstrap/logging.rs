//! 日志初始化与过期日志清理。
//!
//! 相关环境变量：
//! - `RUST_LOG`：日志过滤表达式（默认 `shiguang=info,tower_http=warn`）；
//! - `SHIGUANG_LOG_FORMAT=json|text`：控制台与文件日志是否输出 JSON；
//! - `SHIGUANG_LOG_FILE`：设置后开启按天滚动文件日志（控制台 + 文件双写）；
//! - `SHIGUANG_LOG_KEEP_DAYS`：启动时清理超过保留天数的旧日志文件（默认 30，0 = 不清理）。

use std::path::{Path, PathBuf};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// `SHIGUANG_LOG_FORMAT=json` 是否开启。
pub(super) fn json_format_enabled() -> bool {
    std::env::var("SHIGUANG_LOG_FORMAT")
        .map(|v| v.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
}

/// `SHIGUANG_LOG_FILE` 配置的滚动日志文件路径（空 = 仅控制台）。
pub(super) fn log_file_path() -> Option<PathBuf> {
    std::env::var("SHIGUANG_LOG_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// 初始化日志。返回的 `WorkerGuard` 必须活到进程结束（Drop 时 flush 异步写入的文件日志）；
/// 只输出到控制台时返回 `None`。
pub(super) fn init_tracing() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("shiguang=info,tower_http=warn"));
    let json = json_format_enabled();
    if let Some(path) = log_file_path() {
        // 没有父目录（例如只写了文件名）时落在当前目录
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("shiguang")
            .to_string();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            // 此时日志系统还没初始化，只能用 eprintln 告诉用户，然后退化成仅控制台输出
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
            // 控制台 + 文件双写；两者格式保持一致（json 或 text）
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

/// 清理按天滚动的旧日志文件：只删除形如 `{stem}.YYYY-MM-DD` 且日期早于保留天数的普通文件。
///
/// 注意只认严格 10 位日期后缀的文件，其它文件（如 `shiguang.keepme`）一律不动。
pub(super) fn cleanup_old_logs(
    dir: &Path,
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
