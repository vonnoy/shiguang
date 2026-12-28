//! Live Photo 配对、内嵌实况检测衔接、前端目录清理与缺失文件巡检。

use std::io::SeekFrom;
use std::path::Path;

use tokio::io::{AsyncReadExt, AsyncSeekExt};

use chrono::Utc;

use super::ScannerService;
use super::paths::is_web_root;
use super::paths::relative_path;
use std::path::PathBuf;

/// 读取文件头 / 尾各最多 1MB 做 UUID 匹配（Apple 内容标识位于 EXIF / MOV 元数据，靠近头尾）。
/// 相比整文件读取（原来上限 24MB），内存与磁盘 IO 大幅下降；结果按 (路径, mtime, 大小) 缓存。
const UUID_HEAD_BYTES: u64 = 1024 * 1024;
const UUID_TAIL_BYTES: u64 = 1024 * 1024;

async fn read_uuid_chunks(path: &Path) -> Option<Vec<u8>> {
    let _timing_step = crate::timing::Step::new("service::scanner::pairing::read_uuid_chunks");
    let meta = tokio::fs::metadata(path).await.ok()?;
    if !meta.is_file() {
        return None;
    }
    let len = meta.len();
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let head_len = len.min(UUID_HEAD_BYTES) as usize;
    let mut head = vec![0u8; head_len];
    file.read_exact(&mut head).await.ok()?;
    if len <= UUID_HEAD_BYTES {
        return Some(head);
    }
    let tail_len = len.min(UUID_TAIL_BYTES);
    let mut tail = vec![0u8; tail_len as usize];
    file.seek(SeekFrom::Start(len - tail_len)).await.ok()?;
    file.read_exact(&mut tail).await.ok()?;
    head.extend_from_slice(&tail);
    Some(head)
}

/// 配对键：(小写目录, 小写文件名主干)；没有扩展名的返回 None。
fn live_pair_key(path: &str) -> Option<(String, String)> {
    let (dir, name) = match path.rsplit_once('/') {
        Some((d, n)) => (d, n),
        None => ("", path),
    };
    let (stem, _ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some((dir.to_ascii_lowercase(), stem.to_ascii_lowercase()))
}

fn ext_lower(path: &str) -> String {
    path.rsplit('.')
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

impl ScannerService {
    /// 取某文件的内容标识 UUID（头尾各 1MB，按文件签名缓存，未变化不重复读取）。
    async fn uuids_for(&self, rel: &str, mtime: i64, file_size: i64) -> Vec<String> {
        let _timing_step = crate::timing::Step::new("service::scanner::pairing::uuids_for");
        let key = (rel.to_string(), mtime, file_size);
        if let Some(hit) = self
            .uuid_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
        {
            return hit;
        }
        let uuids = match read_uuid_chunks(&self.config.media_dir.join(rel)).await {
            Some(bytes) => crate::service::live::extract_uuids(&bytes),
            None => Vec::new(),
        };
        let mut cache = self.uuid_cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() > 200_000 {
            cache.clear();
        }
        cache.insert(key, uuids.clone());
        uuids
    }

    /// / 十一：Live Photo 配对。
    /// 规则 1：同目录、同文件名主干、一张照片 + 一个 mov/mp4 视频，且视频时长 ≤ 6 秒。
    /// 规则 2：照片与视频里出现相同的 Apple 内容标识 UUID（文件名不同也能认）。
    /// 命中的视频行写 live_companion_of = 照片 id（之后所有列表默认排除它，只作为照片的"实况"片段播放）。
    pub(super) async fn pair_live_photos(&self) -> anyhow::Result<()> {
        let _timing_step = crate::timing::Step::new("service::scanner::pairing::pair_live_photos");
        let photos = self.trash_repo.list_visible_photos().await?;
        let videos = self.trash_repo.list_unpaired_videos().await?;
        if photos.is_empty() || videos.is_empty() {
            return Ok(());
        }
        let mut photo_by_key: std::collections::HashMap<(String, String), i64> =
            std::collections::HashMap::new();
        for p in &photos {
            if let Some(key) = live_pair_key(&p.path) {
                photo_by_key.entry(key).or_insert(p.id);
            }
        }
        let mut used_photos: std::collections::HashSet<i64> = std::collections::HashSet::new();
        let mut used_videos: std::collections::HashSet<i64> = std::collections::HashSet::new();
        for v in &videos {
            let ext = v
                .path
                .rsplit('.')
                .next()
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "mov" | "mp4") {
                continue;
            }
            let dur = v.duration_ms.unwrap_or(i64::MAX);
            if dur > 6_000 {
                continue;
            }
            let Some(key) = live_pair_key(&v.path) else {
                continue;
            };
            let Some(&photo_id) = photo_by_key.get(&key) else {
                continue;
            };
            if !used_photos.insert(photo_id) {
                continue;
            }
            used_videos.insert(v.id);
            self.trash_repo.set_live_companion(v.id, photo_id).await?;
            tracing::debug!(
                video_id = v.id,
                photo_id,
                "Live Photo 配对：{} ↔ {}",
                v.path,
                photos
                    .iter()
                    .find(|p| p.id == photo_id)
                    .map(|p| p.path.as_str())
                    .unwrap_or("?")
            );
        }

        // 规则 2：内容标识 UUID 配对（处理 iOS 通过不同文件名导出的实况照片）
        let unpaired_photos: Vec<_> = photos
            .iter()
            .filter(|p| !used_photos.contains(&p.id))
            .collect();
        let unpaired_videos: Vec<_> = videos
            .iter()
            .filter(|v| !used_videos.contains(&v.id))
            .collect();
        if unpaired_photos.is_empty() || unpaired_videos.is_empty() {
            return Ok(());
        }
        let mut photo_by_uuid: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        let mut ambiguous_uuids: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        for p in &unpaired_photos {
            if !matches!(
                ext_lower(&p.path).as_str(),
                "heic" | "heif" | "jpg" | "jpeg"
            ) {
                continue;
            }
            for uuid in self.uuids_for(&p.path, p.mtime, p.file_size).await {
                if let Some(prev) = photo_by_uuid.insert(uuid.clone(), p.id)
                    && prev != p.id
                {
                    ambiguous_uuids.insert(uuid);
                }
            }
        }
        if photo_by_uuid.is_empty() {
            return Ok(());
        }
        for v in &unpaired_videos {
            if !matches!(ext_lower(&v.path).as_str(), "mov" | "mp4") {
                continue;
            }
            let dur = v.duration_ms.unwrap_or(i64::MAX);
            if dur > 6_000 {
                continue;
            }
            let mut matched: Option<i64> = None;
            for uuid in self.uuids_for(&v.path, v.mtime, v.file_size).await {
                if ambiguous_uuids.contains(&uuid) {
                    continue;
                }
                if let Some(&photo_id) = photo_by_uuid.get(&uuid)
                    && !used_photos.contains(&photo_id)
                {
                    matched = Some(photo_id);
                    break;
                }
            }
            let Some(photo_id) = matched else {
                continue;
            };
            used_photos.insert(photo_id);
            used_videos.insert(v.id);
            self.trash_repo.set_live_companion(v.id, photo_id).await?;
            tracing::debug!(
                video_id = v.id,
                photo_id,
                "Live Photo 配对（内容标识）：{}",
                v.path
            );
        }
        Ok(())
    }

    pub(super) async fn run_live_detection(&self, photo_id: i64, file: &Path) {
        let _timing_step =
            crate::timing::Step::new("service::scanner::pairing::run_live_detection");
        if let Err(e) = self.live_service.detect_and_extract(photo_id, file).await {
            tracing::warn!("检测内嵌实况照片失败 {}：{e}", file.display());
            let _ = self.media_repo.set_live_video(photo_id, None).await;
        }
    }

    /// 清理已经入库、但位于 `web/dist` 或 `web/public` 的媒体行
    /// （通常是媒体目录 = 项目根目录时，前端构建/网站图标曾被扫进去）。
    pub(super) async fn cleanup_skipped_indexed(&self) -> anyhow::Result<()> {
        let _timing_step =
            crate::timing::Step::new("service::scanner::pairing::cleanup_skipped_indexed");
        let rows = self
            .media_repo
            .list_indexed_with_skipped_dirs(is_web_root(&self.config.media_dir))
            .await?;
        for row in rows {
            if let Some(thumb) = &row.thumb_path {
                let _ = tokio::fs::remove_file(self.config.data_dir.join(thumb)).await;
            }
            if let Some(proxy_rel) = &row.proxy_path {
                self.proxy_service.remove_cached(Some(proxy_rel)).await;
            }
            self.live_service.remove_cached(row.id).await;
            self.media_repo.delete_returning(row.id).await?;
            tracing::debug!(
                media_id = row.id,
                path = %row.path,
                "忽略 web/dist 或 web/public 下的图片并移出媒体库"
            );
        }
        Ok(())
    }

    /// 缺失文件巡检。库里有、本次完整扫描没在磁盘上找到的媒体打上 missing_at；
    /// 文件回来了就清掉标记。只标记，不自动删除数据。
    pub(super) async fn mark_missing_files(&self, files: &[PathBuf]) -> anyhow::Result<()> {
        let _timing_step =
            crate::timing::Step::new("service::scanner::pairing::mark_missing_files");
        let present: std::collections::HashSet<String> = files
            .iter()
            .map(|f| relative_path(&self.config.media_dir, f))
            .collect();
        let rows = self.media_repo.list_scan_paths().await?;
        let now = Utc::now().timestamp();
        for row in rows {
            let exists = present.contains(&row.path);
            if !exists && row.missing_at.is_none() {
                self.media_repo.set_missing_at(row.id, Some(now)).await?;
                tracing::warn!(media_id = row.id, path = %row.path, "巡检：磁盘上找不到媒体文件");
            } else if exists && row.missing_at.is_some() {
                self.media_repo.set_missing_at(row.id, None).await?;
            }
        }
        Ok(())
    }
}
