//! 数据健康概览（后台「数据」页顶部统计条的数据来源）：数据库计数 + 目录占用 + 磁盘剩余 + 局域网地址。
//!
//! 目录遍历（`WalkDir`）是阻塞 IO，统一放进 `tokio::task::spawn_blocking`，不占用 async 工作线程。

use std::path::Path;

use walkdir::WalkDir;

use super::TrashService;
use crate::error::AppError;
use crate::models::HealthOverview;
use crate::service::auto_tag;

/// 递归统计目录下所有普通文件的总字节数（不跟随符号链接）；目录不存在返回 0。
fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

impl TrashService {
    /// 健康概览。数据库计数是几个独立查询（由 SQLite 快速完成），磁盘统计并行放到 blocking 线程。
    pub async fn health(&self) -> Result<HealthOverview, AppError> {
        let _timing_step = crate::timing::Step::new("service::trash::health");
        let total = self.trash_repo.count_visible().await?;
        let missing = self.trash_repo.count_missing().await?;
        let no_thumb = self.trash_repo.count_no_thumb().await?;
        let pending_auto_tag = self.auto_tag_repo.count_unprocessed().await?;
        let trash_count = self.trash_repo.count_trash().await?;
        let places_count = auto_tag::load_places(&self.config.data_dir)
            .map(|(p, _)| p.len())
            .unwrap_or(0);
        let data_dir = self.config.data_dir.clone();
        let backups_dir = self.config.backups_dir();
        let media_dir = self.config.media_dir.clone();
        let db_file = self.config.db_path();
        let wal_file = std::path::PathBuf::from(format!("{}-wal", db_file.display()));
        let (
            data_dir_bytes,
            db_bytes,
            wal_bytes,
            trash_bytes,
            proxies_bytes,
            backups_bytes,
            backups_count,
            disk_free_bytes,
        ) = tokio::task::spawn_blocking(move || {
            // 只数 .sgbackup 文件（导入中的临时文件不算备份份数）
            let count = std::fs::read_dir(&backups_dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.file_name().to_string_lossy().ends_with(".sgbackup"))
                        .count()
                })
                .unwrap_or(0);
            let file_len = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let free = crate::service::upload::free_space_bytes(&media_dir);
            (
                dir_size(&data_dir),
                file_len(&db_file),
                file_len(&wal_file),
                dir_size(&data_dir.join("trash")),
                dir_size(&data_dir.join("proxies")),
                dir_size(&backups_dir),
                count,
                // 平台实现拿不到磁盘信息时返回 u64::MAX，前端展示为 0（未知）
                if free == u64::MAX { 0 } else { free },
            )
        })
        .await
        .unwrap_or((0, 0, 0, 0, 0, 0, 0, 0));
        Ok(HealthOverview {
            total,
            missing,
            no_thumb,
            pending_auto_tag,
            trash_count,
            data_dir_bytes,
            db_bytes,
            wal_bytes,
            trash_bytes,
            proxies_bytes,
            proxy_max_bytes: self.config.proxy_max_bytes,
            backups_bytes,
            backups_count,
            disk_free_bytes,
            places_count,
            trash_days: self.config.trash_days,
            // 手机访问二维码：HTTP 地址 + （开启 HTTPS 时）HTTPS 地址
            lan_urls: {
                let mut urls = Vec::new();
                if let Some(ip) = crate::tls::detect_lan_ip() {
                    urls.push(format!("http://{ip}:{}", self.config.port));
                    if self.config.https_port > 0 {
                        urls.push(format!("https://{ip}:{}", self.config.https_port));
                    }
                }
                urls
            },
            // 构建期注入（build.rs）：方便在后台确认正在跑的是哪次构建
            version: env!("CARGO_PKG_VERSION").to_string(),
            git_sha: env!("SHIGUANG_GIT_SHA").to_string(),
            build_epoch: env!("SHIGUANG_BUILD_EPOCH").parse().unwrap_or(0),
        })
    }
}
