//! 后台数据管理接口（`/api/admin/*`），按资源组拆成三个子模块并把 handler 统一再导出，
//! 路由表（`api/admin/mod.rs`）仍然通过 `data::xxx` 引用，不需要更改：
//!
//! - [`hidden_trash`]：隐藏记录、回收站（单条 / 批量移入、恢复、彻底删除、清空）与软删除；
//! - [`backups`]：备份列表 / 创建 / 删除 / 下载 / 暂存恢复 / 上传导入（`.sgbackup`）；
//! - [`media_health`]：健康概览、重复内容（SHA-256）、相似照片（dHash）、缺失文件（列表 / 重新定位 / 移除记录）。

mod backups;
mod hidden_trash;
mod media_health;
#[cfg(test)]
mod tests;

pub(super) use backups::{
    create_backup, delete_backup, download_backup, import_backup, list_backups, restore_backup,
};
pub(super) use hidden_trash::{
    batch_trash, delete_media, empty_trash, list_hidden, list_trash, purge_trash, restore_hidden,
    restore_trash,
};
pub(super) use media_health::{
    health, list_duplicates, list_missing, list_similar, relocate_missing, remove_missing,
};
