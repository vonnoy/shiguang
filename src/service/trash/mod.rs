//! 回收站（软删，默认保留 30 天）、缺失文件巡检与数据健康概览。
//!
//! 按职责拆成三个子模块（都是 `impl TrashService` 的方法，字段在 `trash` 模块内可见）：
//! - [`recycle`]：移入回收站、恢复、彻底删除、清空、超期清理与后台清理任务；
//! - [`missing`]：缺失文件列表与「移除记录」；
//! - [`health`]：后台数据页的健康概览（统计 + 目录占用 + 磁盘剩余，目录遍历放到 blocking 线程）。
//!
//! 共享的小工具（`move_file`、`trash_days_left`）放在本文件，供子模块 `use super::...` 调用。

mod health;
mod missing;
mod recycle;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;

use crate::config::Config;
use crate::repository::auto_tag::AutoTagRepository;
use crate::repository::media::MediaRepository;
use crate::repository::trash::TrashRepository;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::live::LiveService;
use crate::service::proxy::ProxyService;

/// 回收站与数据健康服务。
pub struct TrashService {
    pub(super) config: Arc<Config>,
    pub(super) media_repo: MediaRepository,
    pub(super) trash_repo: TrashRepository,
    pub(super) auto_tag_repo: AutoTagRepository,
    pub(super) proxy_service: Arc<ProxyService>,
    pub(super) live_service: Arc<LiveService>,
    pub(super) auto_collection_service: Arc<AutoCollectionService>,
}

impl TrashService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        trash_repo: TrashRepository,
        auto_tag_repo: AutoTagRepository,
        proxy_service: Arc<ProxyService>,
        live_service: Arc<LiveService>,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            config,
            media_repo,
            trash_repo,
            auto_tag_repo,
            proxy_service,
            live_service,
            auto_collection_service,
        }
    }
}

/// 移动文件：先 rename（同盘、原子、几乎零开销），失败（例如跨盘）再 copy + 删源。
async fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    let _timing_step = crate::timing::Step::new("service::trash::move_file");
    if let Some(parent) = dst.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
    }
    if tokio::fs::rename(src, dst).await.is_ok() {
        return Ok(());
    }
    tokio::fs::copy(src, dst)
        .await
        .map_err(|e| format!("复制到 {} 失败：{e}", dst.display()))?;
    tokio::fs::remove_file(src)
        .await
        .map_err(|e| format!("删除原文件失败 {}：{e}", src.display()))?;
    Ok(())
}

/// 回收站条目剩余保留天数：向上取整（还剩几小时也算 1 天），已过期 / 正好到期返回 0。
fn trash_days_left(deleted_at: i64, trash_days: i64, now: i64) -> i64 {
    let expire_at = deleted_at + trash_days * 86400;
    let secs = expire_at - now;
    if secs <= 0 { 0 } else { (secs + 86399) / 86400 }
}
