//! 代理缓存维护：LRU 更新时间、容量上限清理与删除。

use std::path::PathBuf;
use std::time::SystemTime;

use super::ProxyService;

impl ProxyService {
    /// 刷新代理文件最后使用时间（用于容量上限的 LRU 清理）。
    pub async fn touch_cached(&self, rel: &str) {
        let _timing_step = crate::timing::Step::new("service::proxy::cache::touch_cached");
        let path = self.config.data_dir.join(rel);
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
                let _ = file.set_modified(SystemTime::now());
            }
        })
        .await;
    }

    /// 代理缓存超过配置上限时，按修改时间从旧到新删除，直到不超限。
    pub async fn enforce_cache_limit(&self) -> usize {
        let _timing_step = crate::timing::Step::new("service::proxy::cache::enforce_cache_limit");
        let max = self.config.proxy_max_bytes;
        if max == 0 {
            return 0;
        }
        let dir = self.config.proxies_dir();
        let (removed, freed) = tokio::task::spawn_blocking(move || {
            let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
            let mut total: u64 = 0;
            for entry in walkdir::WalkDir::new(&dir)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                total += meta.len();
                files.push((entry.into_path(), meta.len(), modified));
            }
            if total <= max {
                return (0usize, 0u64);
            }
            files.sort_by_key(|f| f.2);
            let mut current = total;
            let mut removed = 0usize;
            let mut freed = 0u64;
            for (path, len, _) in files {
                if current <= max {
                    break;
                }
                if std::fs::remove_file(&path).is_ok() {
                    current = current.saturating_sub(len);
                    freed += len;
                    removed += 1;
                }
            }
            (removed, freed)
        })
        .await
        .unwrap_or((0, 0));
        if removed > 0 {
            tracing::info!(
                removed,
                freed_bytes = freed,
                max_bytes = max,
                "代理缓存超过上限，已清理最旧文件"
            );
        }
        removed
    }

    /// 彻底删除时顺手清掉代理缓存文件（不存在的忽略）。
    pub async fn remove_cached(&self, proxy_path: Option<&str>) {
        let _timing_step = crate::timing::Step::new("service::proxy::cache::remove_cached");
        if let Some(rel) = proxy_path {
            let p = self.config.data_dir.join(rel);
            let _ = tokio::fs::remove_file(&p).await;
        }
    }
}
