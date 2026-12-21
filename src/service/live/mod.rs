//! Live Photo：iOS 同名/内容标识 UUID 配对，Android Motion Photo 内嵌视频提取与转码。
//! 字节解析细节在 `extract` 子模块；Android 检测只读文件头 + 尾部并按范围流式复制，不再整文件读入内存。

mod extract;

pub use extract::{extract_uuids, has_motion_markers};

use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::client::ffmpeg::FfmpegClient;
use crate::config::Config;
use crate::repository::media::MediaRepository;
use crate::service::proxy;

pub const LIVE_DIR: &str = "live";
/// 整文件大小上限：超过则跳过内嵌实况检测（避免异常大文件拖慢扫描）。
pub const EMBEDDED_SCAN_MAX_BYTES: u64 = 256 * 1024 * 1024;

pub fn live_rel_path(photo_id: i64) -> String {
    format!("{LIVE_DIR}/{photo_id}.mp4")
}

pub fn live_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(LIVE_DIR)
}

/// Live Photo 服务：Android Motion Photo 内嵌视频提取 / 转码 / 缓存清理。
pub struct LiveService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    ffmpeg: Arc<FfmpegClient>,
}

impl LiveService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        ffmpeg: Arc<FfmpegClient>,
    ) -> Self {
        Self {
            config,
            media_repo,
            ffmpeg,
        }
    }

    /// 删除某张照片提取出的实况视频缓存（照片彻底删除/文件变更时调用）。
    pub async fn remove_cached(&self, id: i64) {
        let _timing_step = crate::timing::Step::new("service::live::remove_cached");
        let dir = live_dir(&self.config.data_dir);
        let _ = tokio::fs::remove_file(dir.join(format!("{id}.mp4"))).await;
        let _ = tokio::fs::remove_file(dir.join(format!("{id}.tmp.mp4"))).await;
        let _ = tokio::fs::remove_file(dir.join(format!("{id}.raw.tmp.mp4"))).await;
    }

    /// 只读头尾探测 Android Motion Photo 内嵌视频范围：返回 `(start, end)` 全局字节偏移。
    async fn detect_embedded_range(
        &self,
        photo_id: i64,
        src: &Path,
        file_size: u64,
    ) -> anyhow::Result<Option<(u64, u64)>> {
        let _timing_step = crate::timing::Step::new("service::live::detect_embedded_range");
        let mut file = tokio::fs::File::open(src).await?;
        let head_len = file_size.min(extract::HEAD_SCAN_BYTES) as usize;
        let mut head = vec![0u8; head_len];
        file.read_exact(&mut head).await?;
        if !extract::has_motion_markers(&head) {
            return Ok(None);
        }
        let mut candidates = extract::candidate_video_starts(&head, file_size);
        let tail_start = file_size.saturating_sub(extract::TAIL_SCAN_BYTES);
        let tail_candidate = if tail_start == 0 {
            extract::tail_video_start(&head, 0, file_size)
        } else {
            file.seek(SeekFrom::Start(tail_start)).await?;
            let mut tail = vec![0u8; (file_size - tail_start) as usize];
            file.read_exact(&mut tail).await?;
            extract::tail_video_start(&tail, tail_start, file_size)
        };
        if let Some(s) = tail_candidate
            && !candidates.contains(&s)
        {
            candidates.push(s);
        }
        for start in candidates {
            if start + 8 > file_size {
                continue;
            }
            let probe_len = (file_size - start).min(520) as usize;
            let mut probe = vec![0u8; probe_len];
            file.seek(SeekFrom::Start(start)).await?;
            if file.read_exact(&mut probe).await.is_err() {
                continue;
            }
            if let Some(fixed) = extract::validate_video_probe(&probe, start) {
                tracing::debug!(media_id = photo_id, start = fixed, "定位到内嵌实况视频范围");
                return Ok(Some((fixed, file_size)));
            }
        }
        Ok(None)
    }

    /// 把 `[start, end)` 的字节流式复制到目标文件（分块读写，内存占用固定 1MB）。
    async fn copy_range(src: &Path, start: u64, end: u64, out_path: &Path) -> anyhow::Result<()> {
        let _timing_step = crate::timing::Step::new("service::live::copy_range");
        let mut file = tokio::fs::File::open(src).await?;
        file.seek(SeekFrom::Start(start)).await?;
        let mut out = tokio::fs::File::create(out_path).await?;
        let mut remaining = end - start;
        let mut buf = vec![0u8; 1024 * 1024];
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..want]).await?;
            out.write_all(&buf[..want]).await?;
            remaining -= want as u64;
        }
        out.flush().await?;
        Ok(())
    }

    /// 扫描时对 JPEG 检查 Android Motion Photo：有内嵌视频就提取并归一化为浏览器可播 MP4，
    /// 写到 `data_dir/live/{photo_id}.mp4` 并更新 DB（live_video_path / live_checked=1）。
    pub async fn detect_and_extract(
        &self,
        photo_id: i64,
        src: &Path,
    ) -> anyhow::Result<Option<String>> {
        let _timing_step = crate::timing::Step::new("service::live::detect_and_extract");
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "jpg" | "jpeg") {
            self.media_repo.set_live_video(photo_id, None).await?;
            return Ok(None);
        }
        let file_size = tokio::fs::metadata(src).await?.len();
        if file_size > EMBEDDED_SCAN_MAX_BYTES {
            tracing::debug!(
                media_id = photo_id,
                size = file_size,
                "照片过大，跳过内嵌实况检测"
            );
            self.media_repo.set_live_video(photo_id, None).await?;
            return Ok(None);
        }
        let Some((start, end)) = self.detect_embedded_range(photo_id, src, file_size).await? else {
            self.remove_cached(photo_id).await;
            self.media_repo.set_live_video(photo_id, None).await?;
            return Ok(None);
        };
        let video_len = end - start;
        let dir = live_dir(&self.config.data_dir);
        tokio::fs::create_dir_all(&dir).await?;
        let raw_tmp = dir.join(format!("{photo_id}.raw.tmp.mp4"));
        let tmp_out = dir.join(format!("{photo_id}.tmp.mp4"));
        let out = dir.join(format!("{photo_id}.mp4"));
        let _ = tokio::fs::remove_file(&raw_tmp).await;
        let _ = tokio::fs::remove_file(&tmp_out).await;
        Self::copy_range(src, start, end, &raw_tmp).await?;

        let mut needs_transcode = false;
        if self.ffmpeg.has_ffprobe() {
            match self.ffmpeg.probe(&raw_tmp).await {
                Some(meta) if meta.video_codec.is_some() => {
                    needs_transcode = !proxy::video_is_browser_safe(
                        "live.mp4",
                        meta.video_codec.as_deref(),
                        meta.audio_codec.as_deref(),
                    ) || !proxy::preview_dimensions_ok(meta.width, meta.height);
                }
                _ => {
                    let _ = tokio::fs::remove_file(&raw_tmp).await;
                    anyhow::bail!("提取出的内嵌实况视频无法解析");
                }
            }
        }

        if needs_transcode {
            if !self.ffmpeg.has_ffmpeg() {
                let _ = tokio::fs::remove_file(&raw_tmp).await;
                anyhow::bail!("内嵌实况视频需要转码，但没有可用的 ffmpeg");
            }
            let result = self
                .ffmpeg
                .transcode_preview_video(&raw_tmp, &tmp_out, 300)
                .await;
            let _ = tokio::fs::remove_file(&raw_tmp).await;
            if let Err(e) = result {
                let _ = tokio::fs::remove_file(&tmp_out).await;
                anyhow::bail!("实况视频转码失败：{e}");
            }
            tokio::fs::rename(&tmp_out, &out).await?;
        } else {
            let _ = tokio::fs::remove_file(&out).await;
            tokio::fs::rename(&raw_tmp, &out).await?;
        }

        let rel = live_rel_path(photo_id);
        self.media_repo.set_live_video(photo_id, Some(&rel)).await?;
        tracing::info!(
            media_id = photo_id,
            live = %rel,
            embedded_bytes = video_len,
            transcoded = needs_transcode,
            "提取 Android Motion Photo 实况视频"
        );
        Ok(Some(rel))
    }
}
