//! 全量扫描循环与单文件入库（元数据解析、缩略图、感知哈希、实况检测）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use chrono::Utc;

use super::ScannerService;
use super::paths::{
    collect_media_files, is_skipped_relative_in_media_dir, kind_for, relative_path,
};
use crate::models::MediaRow;
use crate::repository::media::NewMedia;
use crate::service::metadata;
use crate::service::video::VideoMeta;

/// 去掉 Windows 规范化路径前缀 `\\?\`：
/// config 里的媒体目录经过 `canonicalize` 可能带前缀，而 notify 事件路径通常不带，比较前要统一。
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

/// 把事件路径换算成相对媒体目录的 `/` 分隔相对路径（兼容带 / 不带 `\\?\` 前缀）。
/// 不在媒体目录内返回 `None`。
fn relative_to_media(media_dir: &Path, path: &Path) -> Option<String> {
    let rel = path
        .strip_prefix(media_dir)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            let p = strip_verbatim(path);
            let base = strip_verbatim(media_dir);
            p.strip_prefix(&base).ok().map(Path::to_path_buf)
        })?;
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    if rel.is_empty() { None } else { Some(rel) }
}

enum Outcome {
    Added,
    Updated,
    Skipped,
}

/// 阻塞计算文件 SHA-256；失败只记录警告并返回 None。
async fn compute_hash(file: &Path) -> Option<String> {
    let _timing_step = crate::timing::Step::new("service::scanner::scan::compute_hash");
    let path = file.to_path_buf();
    match tokio::task::spawn_blocking(move || crate::service::hash::sha256_file(&path)).await {
        Ok(Ok(hash)) => Some(hash),
        Ok(Err(err)) => {
            tracing::warn!("计算文件哈希失败 {}：{err}", file.display());
            None
        }
        Err(join_err) => {
            tracing::warn!("哈希子任务异常 {}：{join_err}", file.display());
            None
        }
    }
}

/// 把拍摄时间（UTC Unix 秒）换算成服务器本地的 (月-日 "MM-DD", 年)，存库供"那年今日"索引。
fn local_day_parts(taken_at: i64) -> (String, i64) {
    use chrono::{DateTime, Datelike, Local};
    match DateTime::from_timestamp(taken_at, 0) {
        Some(utc) => {
            let local = utc.with_timezone(&Local);
            (
                format!("{:02}-{:02}", local.month(), local.day()),
                local.year() as i64,
            )
        }
        None => ("01-01".to_string(), 1970),
    }
}

impl ScannerService {
    pub(super) async fn run_scan(self: &Arc<Self>) -> anyhow::Result<()> {
        let _timing_step = crate::timing::Step::new("service::scanner::scan::run_scan");
        let media_dir = self.config.media_dir.clone();
        let data_dir = self.config.data_dir.clone();
        let files =
            tokio::task::spawn_blocking(move || collect_media_files(&media_dir, &data_dir)).await?;

        // 把以前误扫进来的 web/dist、web/public 图片从媒体库里清掉（含缩略图/代理缓存）
        self.cleanup_skipped_indexed().await?;

        {
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            st.total = files.len();
        }
        tracing::debug!(
            total = files.len(),
            "开始扫描 {}",
            self.config.media_dir.display()
        );

        // 已有记录一次性载入内存：扫描期间每个文件直接查 map，省掉 N 次 find_by_path 查询。
        // 包含回收站里的行，避免同路径重新入库时撞 UNIQUE。
        let existing_by_path: Arc<HashMap<String, MediaRow>> = Arc::new(
            self.media_repo
                .list_all_for_scan()
                .await?
                .into_iter()
                .map(|row| (row.path.clone(), row))
                .collect(),
        );

        // 有限并发处理文件：元数据解析与缩略图生成多为 IO/解码等待，3 路并发明显提速。
        const SCAN_CONCURRENCY: usize = 3;
        let mut iter = files.iter().cloned();
        let mut set: tokio::task::JoinSet<(String, anyhow::Result<Outcome>)> =
            tokio::task::JoinSet::new();
        loop {
            while set.len() < SCAN_CONCURRENCY {
                let Some(file) = iter.next() else { break };
                let rel = relative_path(&self.config.media_dir, &file);
                {
                    let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    st.current = Some(rel.clone());
                }
                let existing = existing_by_path.get(&rel).cloned();
                let service = Arc::clone(self);
                set.spawn(async move {
                    let outcome = service.process_file(&file, &rel, existing).await;
                    (rel, outcome)
                });
            }
            let Some(joined) = set.join_next().await else {
                break;
            };
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            st.processed += 1;
            match joined {
                Ok((_rel, Ok(Outcome::Added))) => st.added += 1,
                Ok((_rel, Ok(Outcome::Updated))) => st.updated += 1,
                Ok((_rel, Ok(Outcome::Skipped))) => st.skipped += 1,
                Ok((rel, Err(err))) => {
                    st.failed += 1;
                    tracing::warn!("处理失败 {rel}：{err:#}");
                }
                Err(join_err) => {
                    st.failed += 1;
                    tracing::warn!("扫描子任务异常终止：{join_err}");
                }
            }
        }
        // Live Photo 配对（同名照片 + 短视频）与缺失文件巡检（只标记，不删数据）
        self.pair_live_photos().await?;
        self.mark_missing_files(&files).await?;
        Ok(())
    }

    async fn process_file(
        &self,
        file: &Path,
        rel: &str,
        mut existing: Option<MediaRow>,
    ) -> anyhow::Result<Outcome> {
        let _timing_step = crate::timing::Step::new("service::scanner::scan::process_file");
        let kind = kind_for(file).ok_or_else(|| anyhow::anyhow!("不是媒体文件"))?;
        let fs_meta = tokio::fs::metadata(file).await?;
        let file_size = fs_meta.len() as i64;
        let mtime = fs_meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // 断点续跑的关键判断：没变化、不在回收站、缩略图已就绪（视频还要已有编码信息）→ 跳过
        if let Some(row) = &existing {
            if row.deleted_at.is_none()
                && row.file_size == file_size
                && row.mtime == mtime
                && row.thumb_path.is_some()
                && (row.kind != "video" || row.video_codec.is_some())
            {
                // 老库升级：补算内容哈希（重复检测 / 秒传用）
                if row.content_hash.is_none()
                    && let Some(hash) = compute_hash(file).await
                {
                    let _ = self.media_repo.set_content_hash(row.id, &hash).await;
                }
                // 老库升级：补算相似照片感知哈希
                if row.kind == "photo"
                    && row.perceptual_hash.is_none()
                    && let Some(thumb) = &row.thumb_path
                {
                    let thumb_path = self.config.data_dir.join(thumb);
                    if let Ok(Some(h)) = tokio::task::spawn_blocking(move || {
                        crate::service::similar::dhash_file(&thumb_path)
                    })
                    .await
                    {
                        let _ = self.media_repo.set_perceptual_hash(row.id, Some(&h)).await;
                    }
                }
                // 老库升级后补查一次 Android Motion Photo 内嵌视频
                if row.kind == "photo" && row.live_checked == 0 {
                    self.run_live_detection(row.id, file).await;
                }
                return Ok(Outcome::Skipped);
            }
            // 旧的代理缓存/回收站文件失效了，先清掉（源文件变了或原路径出现新文件）
            if let Some(proxy_rel) = &row.proxy_path {
                self.proxy_service.remove_cached(Some(proxy_rel)).await;
            }
            if let Some(trash_rel) = &row.trash_path {
                let _ = tokio::fs::remove_file(self.config.data_dir.join(trash_rel)).await;
            }
        }

        // 1) 解析元数据（同时计算内容哈希）。
        // 刚上传的文件在落盘时已经算过 SHA-256：优先复用（大小一致才采信），避免大文件被整读两遍。
        let content_hash = match crate::service::hash::take_known_hash(
            &self.known_hashes,
            rel,
            file_size as u64,
        ) {
            Some(hash) => Some(hash),
            None => compute_hash(file).await,
        };
        let (new_media, orientation) = match kind {
            "photo" => {
                let path = file.to_path_buf();
                let mut meta =
                    tokio::task::spawn_blocking(move || metadata::read_photo_meta(&path)).await?;
                // / 九：HEIC 等 image crate 读不出尺寸的格式，用 ffprobe 兜底读宽高
                if meta.width.is_none() || meta.height.is_none() {
                    // 先试 Tile Grid 完整尺寸（iPhone HEIC 多格拼接，-show_streams 只能看到单块 512×512）
                    if let Some((mut w, mut h)) = self.ffmpeg.probe_stream_group_size(file).await {
                        if matches!(meta.orientation, 5..=8) {
                            std::mem::swap(&mut w, &mut h);
                        }
                        if meta.width.is_none() {
                            meta.width = Some(w);
                        }
                        if meta.height.is_none() {
                            meta.height = Some(h);
                        }
                    } else if let Some(m) = self.ffmpeg.probe(file).await {
                        if meta.width.is_none() {
                            meta.width = m.width;
                        }
                        if meta.height.is_none() {
                            meta.height = m.height;
                        }
                    }
                }
                let (taken_at, source) = match meta.taken_at {
                    Some(t) => (t, "exif"),
                    None => (mtime, "mtime"),
                };
                let (taken_local_md, taken_local_year) = local_day_parts(taken_at);
                (
                    NewMedia {
                        path: rel.to_string(),
                        kind: kind.to_string(),
                        taken_at,
                        taken_at_source: source.to_string(),
                        taken_local_md,
                        taken_local_year,
                        duration_ms: None,
                        width: meta.width,
                        height: meta.height,
                        file_size,
                        mtime,
                        gps_lat: meta.gps.map(|g| g.lat),
                        gps_lon: meta.gps.map(|g| g.lon),
                        video_codec: None,
                        audio_codec: None,
                        content_hash: content_hash.clone(),
                        perceptual_hash: None,
                    },
                    meta.orientation,
                )
            }
            _ => {
                let mut vmeta = VideoMeta::default();
                if let Some(m) = self.ffmpeg.probe(file).await {
                    vmeta = m;
                }
                let (taken_at, source) = match vmeta.taken_at {
                    Some(t) => (t, "video_meta"),
                    None => (mtime, "mtime"),
                };
                let (taken_local_md, taken_local_year) = local_day_parts(taken_at);
                (
                    NewMedia {
                        path: rel.to_string(),
                        kind: kind.to_string(),
                        taken_at,
                        taken_at_source: source.to_string(),
                        taken_local_md,
                        taken_local_year,
                        duration_ms: vmeta.duration_ms,
                        width: vmeta.width,
                        height: vmeta.height,
                        file_size,
                        mtime,
                        gps_lat: vmeta.gps.map(|g| g.lat),
                        gps_lon: vmeta.gps.map(|g| g.lon),
                        video_codec: vmeta.video_codec.clone(),
                        audio_codec: vmeta.audio_codec.clone(),
                        content_hash: content_hash.clone(),
                        perceptual_hash: None,
                    },
                    1,
                )
            }
        };

        // 自动重新定位：新路径的内容哈希匹配某条缺失记录时，沿用原 id（保留标签与帖子关联）
        let mut relocated = false;
        if existing.is_none()
            && let Some(hash) = new_media.content_hash.as_deref()
            && let Some(missing) = self.media_repo.find_missing_by_hash(hash).await?
        {
            self.media_repo
                .relocate_meta(missing.id, &new_media, None)
                .await?;
            tracing::info!(
                media_id = missing.id,
                old_path = %missing.path,
                new_path = %new_media.path,
                "按内容哈希重新定位缺失媒体"
            );
            existing = Some(missing);
            relocated = true;
        }

        // 2) 落库：新文件 INSERT，老文件 UPDATE（拿到 id 才能算缩略图路径）
        let (id, is_new) = match &existing {
            Some(row) => {
                if !relocated {
                    self.media_repo
                        .update_meta(row.id, &new_media, None)
                        .await?;
                }
                (row.id, false)
            }
            None => {
                let id = self.media_repo.insert(&new_media).await?;
                (id, true)
            }
        };

        // 3) 缩略图：thumbs/{id % 256}/{id}.jpg（按 id 分 256 个子目录，避免单目录文件过多）
        let thumb_rel = format!("thumbs/{}/{}.jpg", id.rem_euclid(256), id);
        let thumb_abs = self.config.data_dir.join(&thumb_rel);
        match self
            .thumbnail_service
            .generate_for(id, kind, file, orientation, &thumb_abs)
            .await
        {
            Ok(()) => {
                self.media_repo.set_thumb_path(id, Some(&thumb_rel)).await?;
                if kind == "photo" {
                    let thumb_for_hash = thumb_abs.clone();
                    match tokio::task::spawn_blocking(move || {
                        crate::service::similar::dhash_file(&thumb_for_hash)
                    })
                    .await
                    {
                        Ok(Some(hash)) => {
                            self.media_repo.set_perceptual_hash(id, Some(&hash)).await?;
                        }
                        Ok(None) => {
                            let _ = self.media_repo.set_perceptual_hash(id, None).await;
                        }
                        Err(err) => tracing::warn!("计算感知哈希任务异常：{err}"),
                    }
                }
            }
            Err(err) => {
                // 不当作致命错误：记录本身已入库，thumb_path 保持 NULL，下次扫描自动重试
                tracing::warn!("缩略图生成失败 {rel}：{err}");
                self.media_repo.set_thumb_path(id, None).await?;
            }
        }

        // Android Motion Photo（JPEG 内嵌 MP4）提取为实况视频缓存
        if kind == "photo" {
            if existing.is_some() {
                self.live_service.remove_cached(id).await;
            }
            self.run_live_detection(id, file).await;
        }

        Ok(if is_new {
            Outcome::Added
        } else {
            Outcome::Updated
        })
    }

    /// 增量扫描：只处理文件监听送来的路径（新增 / 修改 / 删除 / 改名后的新旧路径）。
    ///
    /// 与全量扫描的区别：
    /// - 不遍历媒体目录、不全量载入媒体行：每个路径用 `find_by_path` 单点查询；
    /// - 不跑全局 `mark_missing_files`：只有「路径已不存在」的记录会被标记缺失；
    /// - 结束后仍跑一次 `pair_live_photos`（只读可见照片与未配对视频，代价可控），保证配对状态正确。
    pub(super) async fn run_scan_incremental(
        self: &Arc<Self>,
        paths: Vec<PathBuf>,
    ) -> anyhow::Result<()> {
        let _timing_step = crate::timing::Step::new("service::scanner::scan::run_scan_incremental");
        let media_dir = self.config.media_dir.clone();
        // 数据目录若位于媒体目录内（默认 ./data 就在媒体目录下）：里面的缩略图 / 代理图片一律不处理
        let data_rel = relative_to_media(&media_dir, &self.config.data_dir);

        // 规整为相对路径并去重：只保留媒体目录内、不在跳过规则里的白名单媒体文件
        let mut rel_to_path: HashMap<String, PathBuf> = HashMap::new();
        for p in paths {
            let Some(rel) = relative_to_media(&media_dir, &p) else {
                continue;
            };
            if is_skipped_relative_in_media_dir(&media_dir, &rel) {
                continue;
            }
            // 与文件监听、全量扫描保持同一口径：数据目录 / 跳过目录（node_modules、隐藏目录等）里的路径忽略
            if let Some(drel) = data_rel.as_deref()
                && (rel == drel || rel.starts_with(&format!("{drel}/")))
            {
                continue;
            }
            let cleaned = rel.replace('\\', "/");
            if let Some((dirs, _file)) = cleaned.rsplit_once('/')
                && dirs.split('/').any(super::paths::is_skipped_dir_name)
            {
                continue;
            }
            // 目录级事件（如新建 / 移动整个文件夹）：枚举目录内文件耗时不可控，直接升级为全量扫描
            if p.is_dir() {
                self.ensure_scan_soon();
                continue;
            }
            // 删除 / 改名事件也要靠扩展名判断：只关心白名单媒体文件
            if kind_for(&p).is_none() {
                continue;
            }
            rel_to_path.insert(rel, p);
        }

        {
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            st.total = rel_to_path.len();
        }
        tracing::debug!(files = rel_to_path.len(), "开始增量扫描");

        // 与全量扫描相同的有限并发（3 路）
        const SCAN_CONCURRENCY: usize = 3;
        let mut iter = rel_to_path.into_iter();
        let mut set: tokio::task::JoinSet<(String, anyhow::Result<Outcome>)> =
            tokio::task::JoinSet::new();
        loop {
            while set.len() < SCAN_CONCURRENCY {
                let Some((rel, path)) = iter.next() else {
                    break;
                };
                {
                    let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    st.current = Some(rel.clone());
                }
                let service = Arc::clone(self);
                set.spawn(async move {
                    let outcome = service.process_incremental_path(&path, &rel).await;
                    (rel, outcome)
                });
            }
            let Some(joined) = set.join_next().await else {
                break;
            };
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            st.processed += 1;
            match joined {
                Ok((_rel, Ok(Outcome::Added))) => st.added += 1,
                Ok((_rel, Ok(Outcome::Updated))) => st.updated += 1,
                Ok((_rel, Ok(Outcome::Skipped))) => st.skipped += 1,
                Ok((rel, Err(err))) => {
                    st.failed += 1;
                    tracing::warn!("增量处理失败 {rel}：{err:#}");
                }
                Err(join_err) => {
                    st.failed += 1;
                    tracing::warn!("增量扫描子任务异常终止：{join_err}");
                }
            }
        }
        // 新增 / 改名后的文件可能与同目录的照片 / 视频形成新的 Live Photo 配对
        self.pair_live_photos().await?;
        Ok(())
    }

    /// 增量路径的单文件处理：
    /// - 文件存在：走与全量扫描相同的 `process_file`（未变化会自动跳过；之前缺失的文件回来会清掉缺失标记）；
    /// - 文件不存在：视为删除 / 改名的旧路径，标记记录缺失并解除 Live 伴生视频配对。
    async fn process_incremental_path(&self, file: &Path, rel: &str) -> anyhow::Result<Outcome> {
        let exists = tokio::fs::metadata(file)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false);
        if !exists {
            return self.mark_removed_path(rel).await;
        }
        let existing = self.media_repo.find_by_path(rel).await?;
        let was_missing = existing.as_ref().and_then(|r| r.missing_at).is_some();
        let existing_id = existing.as_ref().map(|r| r.id);
        let outcome = self.process_file(file, rel, existing).await?;
        if was_missing && let Some(id) = existing_id {
            self.media_repo.set_missing_at(id, None).await?;
            tracing::info!(media_id = id, path = %rel, "增量扫描：之前缺失的文件已恢复");
        }
        Ok(outcome)
    }

    /// 路径对应的文件从磁盘消失（删除 / 改名旧路径）：标记缺失；若是 Live 伴生视频则解除配对。
    /// 数据库里没有这条记录、或记录在回收站里（由回收站流程管理）时直接跳过。
    async fn mark_removed_path(&self, rel: &str) -> anyhow::Result<Outcome> {
        let Some(row) = self.media_repo.find_by_path(rel).await? else {
            return Ok(Outcome::Skipped);
        };
        if row.deleted_at.is_some() {
            return Ok(Outcome::Skipped);
        }
        let mut changed = false;
        if row.missing_at.is_none() {
            self.media_repo
                .set_missing_at(row.id, Some(Utc::now().timestamp()))
                .await?;
            tracing::warn!(media_id = row.id, path = %rel, "增量扫描：磁盘上找不到媒体文件，已标记缺失");
            changed = true;
        }
        if row.live_companion_of.is_some() {
            self.trash_repo.clear_live_companion(row.id).await?;
            tracing::info!(
                media_id = row.id,
                path = %rel,
                "增量扫描：伴生视频已移走，解除 Live Photo 配对"
            );
            changed = true;
        }
        Ok(if changed {
            Outcome::Updated
        } else {
            Outcome::Skipped
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_day_parts_uses_server_timezone() {
        let ts = 1_714_564_800; // 2024-05-01T12:00:00Z
        let expected = chrono::DateTime::from_timestamp(ts, 0)
            .unwrap()
            .with_timezone(&chrono::Local);
        let (md, year) = local_day_parts(ts);
        assert_eq!(md, expected.format("%m-%d").to_string());
        assert_eq!(year, chrono::Datelike::year(&expected) as i64);
    }
}
