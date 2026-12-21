//! 上传临时文件创建、原子落盘与残留 `.part` 清理。

use std::path::PathBuf;

use chrono::Local;
use tokio::fs::File;

use super::paths::{normalize_rel_path, uuid_file_name};
use super::{UploadService, UploadTarget};
use crate::error::AppError;
use crate::models::UploadedFile;

/// 分片完成后的结果。
pub struct ChunkComplete {
    pub uploaded: UploadedFile,
    pub duplicate: bool,
    pub new_file: bool,
}

impl UploadService {
    /// 清理媒体目录里超期残留的 `.part` 临时文件（进程异常退出时可能留下）。
    pub async fn cleanup_stale_partials(&self, max_age: std::time::Duration) -> usize {
        let _timing_step =
            crate::timing::Step::new("service::upload::files::cleanup_stale_partials");
        let media_dir = self.config.media_dir.clone();
        let removed = tokio::task::spawn_blocking(move || {
            let now = std::time::SystemTime::now();
            let mut removed = 0usize;
            for entry in walkdir::WalkDir::new(&media_dir)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if !name.ends_with(".part") {
                    continue;
                }
                let expired = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| now.duration_since(t).ok())
                    .is_some_and(|age| age > max_age);
                if expired && std::fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
            removed
        })
        .await
        .unwrap_or(0);
        // 同步清理过期的分片上传会话元数据
        let sessions_dir = self.sessions_dir();
        let _ = tokio::task::spawn_blocking(move || {
            let now = std::time::SystemTime::now();
            if let Ok(rd) = std::fs::read_dir(&sessions_dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if !entry.file_name().to_string_lossy().ends_with(".json") {
                        continue;
                    }
                    let expired = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| now.duration_since(t).ok())
                        .is_some_and(|age| age > max_age);
                    if expired {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        })
        .await;
        if removed > 0 {
            tracing::info!(count = removed, "清理残留的上传临时文件");
        }
        removed
    }

    /// 在媒体目录里为上传创建唯一的 `.part` 临时文件（目标文件名使用 UUIDv7）。
    /// 返回目标信息与已打开的临时文件。
    pub async fn create_partial(
        &self,
        preferred: Option<&str>,
        original_name: &str,
    ) -> Result<(UploadTarget, File), AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::files::create_partial");
        let media_dir = &self.config.media_dir;
        let data_dir = &self.config.data_dir;
        let date_folder = Local::now().format("%Y-%m-%d").to_string();
        let (base_rel, file_name) = normalize_rel_path(preferred, original_name, &date_folder)?;
        let dir_part = base_rel.rsplit_once('/').map(|(d, _)| d);
        // 数据目录保护：如果落盘位置落在 data_dir 里（比如默认 data_dir = media_dir/data）拒绝
        let base_abs = media_dir.join(&base_rel);
        if base_abs.starts_with(data_dir) {
            return Err(AppError::BadRequest(
                "不能上传到数据目录（data）里".to_string(),
            ));
        }

        for _ in 0..16u32 {
            let candidate_name = uuid_file_name(&file_name);
            let rel = match dir_part {
                Some(d) => format!("{d}/{candidate_name}"),
                None => candidate_name.clone(),
            };
            let abs_final = media_dir.join(&rel);
            if abs_final.exists() {
                continue;
            }
            if let Some(parent) = abs_final.parent() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| AppError::Internal(anyhow::anyhow!("创建上传目录失败：{e}")))?;
            }
            // 与正式文件同目录的 .part：扩展名是 .part，扫描器不会当作媒体
            let part_path = abs_final.with_file_name(format!("{candidate_name}.part"));
            match tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part_path)
                .await
            {
                Ok(file) => {
                    return Ok((
                        UploadTarget {
                            rel_path: rel,
                            abs_final,
                            part_path,
                            file_name: candidate_name,
                        },
                        file,
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(AppError::Internal(anyhow::anyhow!(
                        "创建上传临时文件失败：{e}"
                    )));
                }
            }
        }
        Err(AppError::Internal(anyhow::anyhow!(
            "生成唯一上传文件名失败，请重试"
        )))
    }

    /// 写完后把 `.part` 原子改名成正式文件。
    pub async fn finalize(&self, target: &UploadTarget) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::upload::files::finalize");
        tokio::fs::rename(&target.part_path, &target.abs_final)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("保存上传文件失败：{e}")))?;
        Ok(())
    }

    /// 失败/中止时清理临时文件。
    pub async fn discard_partial(&self, target: &UploadTarget) {
        let _timing_step = crate::timing::Step::new("service::upload::files::discard_partial");
        let _ = tokio::fs::remove_file(&target.part_path).await;
    }

    /// 分片上传临时文件路径（给定会话的相对路径与文件名）。
    pub(super) fn part_path_for_owned(&self, rel_path: &str, file_name: &str) -> PathBuf {
        self.config
            .media_dir
            .join(rel_path)
            .with_file_name(format!("{file_name}.part"))
    }
}
