//! 浏览器显示代理：HEIC/HEIF 照片与不兼容视频的按需转码缓存。
//! 原文件不改；同一媒体的任务去重，并限制同时运行的 ffmpeg 数量。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::Context;
use tokio::sync::Semaphore;

use crate::client::ffmpeg::FfmpegClient;
use crate::config::Config;
use crate::error::AppError;
use crate::models::MediaRow;
use crate::repository::media::MediaRepository;
use crate::service::thumbnail;

/// 需要转 JPEG 代理的照片格式（image crate 不支持解码）
pub const PHOTO_PROXY_EXTS: &[&str] = &["heic", "heif"];

pub fn ext_lower(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn needs_photo_proxy(path: &str) -> bool {
    PHOTO_PROXY_EXTS.contains(&ext_lower(path).as_str())
}

/// 照片显示代理的最长边（像素）：与 HEIC 代理规格一致。
pub const PHOTO_PROXY_MAX_EDGE: u32 = 2560;

/// 照片是否属于「大图」：最长边超过显示代理上限（GIF 动图除外，保留原样）。
/// 不少电视 / 机顶盒的 GPU 最大纹理边长是 4096，手机原图（4032×3024、3213×5712 等）
/// 会被浏览器拆成多块纹理再合成，低端 GPU 上会出现黑色网格 / 黑线闪烁。
/// 统一按 2560px JPEG 显示（原文件仍可通过 /file 下载）即可避开该问题，也大幅降低解码内存。
pub fn photo_needs_scaled_proxy(row: &MediaRow) -> bool {
    if ext_lower(&row.path) == "gif" {
        return false;
    }
    match (row.width, row.height) {
        (Some(w), Some(h)) => w > 0 && h > 0 && w.max(h) > PHOTO_PROXY_MAX_EDGE as i64,
        _ => false,
    }
}

/// 视频是否浏览器可直接播放（保守判断：识别不到编码时按"可以"处理，不折腾老库）。
pub fn video_is_browser_safe(
    path: &str,
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
) -> bool {
    let ext = ext_lower(path);
    let Some(vc) = video_codec else {
        return ext != "mkv" && ext != "avi";
    };
    let audio_ok = matches!(audio_codec, None | Some("aac") | Some("mp3"));
    match ext.as_str() {
        "mp4" | "m4v" | "mov" => vc == "h264" && audio_ok,
        "webm" => {
            matches!(vc, "vp8" | "vp9" | "av1")
                && matches!(audio_codec, None | Some("opus") | Some("vorbis"))
        }
        _ => false,
    }
}

/// 预览代理的安全尺寸：宽 ≤1920 且 高 ≤1080。
/// 很多桌面 H.264 硬件解码路径对竖屏高分辨率（如 1080×1920）兼容性差（有声音但黑屏），
/// 竖屏视频统一转成高度 ≤1080 的预览代理（例如 608×1080）；原文件不动。
/// 宽高未知（老数据/没 ffprobe）时按安全处理。
pub fn preview_dimensions_ok(width: Option<i64>, height: Option<i64>) -> bool {
    match (width, height) {
        (Some(w), Some(h)) => (1..=1920).contains(&w) && (1..=1080).contains(&h),
        _ => true,
    }
}

/// 这张媒体是否需要（或已经有）显示代理。
pub fn needs_proxy(row: &MediaRow) -> bool {
    if row.kind == "photo" {
        needs_photo_proxy(&row.path) || photo_needs_scaled_proxy(row)
    } else {
        if !video_is_browser_safe(
            &row.path,
            row.video_codec.as_deref(),
            row.audio_codec.as_deref(),
        ) {
            return true;
        }
        !preview_dimensions_ok(row.width, row.height)
    }
}

/// 代理方案版本号：代理生成参数或路径规范变化时递增。
/// 同时用于 `/view` URL 的 `pv=` 查询参数，确保浏览器不会命中旧代理的 HTTP 缓存
/// （旧代理即便服务端已重新生成，只要 URL 不变仍可能被 `max-age` 缓存成黑屏视频）。
/// v3：预览统一 Main@4.0 / 30fps / 宽≤1920 高≤1080，规避桌面竖屏硬件解码黑屏。
pub const PROXY_SCHEME_VERSION: u32 = 3;

/// 代理缓存的相对路径（相对 data_dir）。
/// 视频代理用 `.v2.mp4`：v2 起把缩放约束改为「最长边 ≤ 1920」（旧版 `min(1920,iw)` 只约束宽度，
/// 竖屏 4K 会产出 1920×3414 这种超过桌面硬件 H.264 解码器上限的视频，表现为黑屏）。
/// 旧路径不会被复用，读到旧 proxy_path 会自动重新生成并清理。
pub fn proxy_rel_path(id: i64, kind: &str) -> String {
    let ext = if kind == "video" { "mp4" } else { "jpg" };
    if kind == "video" {
        format!(
            "proxies/{}/{}.v{}.{}",
            id.rem_euclid(256),
            id,
            PROXY_SCHEME_VERSION,
            ext
        )
    } else {
        format!("proxies/{}/{}.{}", id.rem_euclid(256), id, ext)
    }
}

/// 数据库里记录的代理路径是否是当前版本的缓存（旧版本/缺失都不算 ready）。
pub fn is_current_proxy(row: &MediaRow) -> bool {
    row.proxy_path
        .as_deref()
        .is_some_and(|rel| rel == proxy_rel_path(row.id, &row.kind))
}

/// 同时进行的 ffmpeg 转码上限。
const PROXY_MAX_CONCURRENCY: usize = 2;

/// 显示代理当前状态（/prepare 接口与前端轮询用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewState {
    Ready,
    Pending,
    /// 生成失败且仍在冷却期内：带上失败原因，前端应停止轮询并展示重试按钮
    Failed(String),
}

impl ViewState {
    pub fn as_str(&self) -> &'static str {
        match self {
            ViewState::Ready => "ready",
            ViewState::Pending => "pending",
            ViewState::Failed(_) => "failed",
        }
    }
}

/// 失败记录：时间 + 原因（冷却期内不再重复启动 ffmpeg）。
struct FailureInfo {
    at: Instant,
    message: String,
}

/// 显示代理服务：按需后台转码 + 缓存 + 并发去重 + 失败冷却。
pub struct ProxyService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    ffmpeg: Arc<FfmpegClient>,
    /// 正在生成代理的媒体 id（防同一媒体并发转码）
    tasks: Arc<Mutex<HashSet<i64>>>,
    /// 限制同时运行的 ffmpeg 转码数量
    semaphore: Arc<Semaphore>,
    /// 正在转码任务的进度百分比（0..=100）
    progress: Arc<Mutex<HashMap<i64, u8>>>,
    /// 最近失败记录（冷却期内直接返回 failed）
    failures: Mutex<HashMap<i64, FailureInfo>>,
}

impl ProxyService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        ffmpeg: Arc<FfmpegClient>,
    ) -> Self {
        Self {
            config,
            media_repo,
            ffmpeg,
            tasks: Arc::new(Mutex::new(HashSet::new())),
            semaphore: Arc::new(Semaphore::new(PROXY_MAX_CONCURRENCY)),
            progress: Arc::new(Mutex::new(HashMap::new())),
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// 查询某媒体当前代理转码进度（未在转码返回 None）。
    pub fn progress_for(&self, id: i64) -> Option<u8> {
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .copied()
    }

    fn set_progress(&self, id: i64, pct: u8) {
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, pct);
    }

    fn clear_failure(&self, id: i64) {
        self.failures
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
    }

    fn record_failure(&self, id: i64, message: &str) {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        if failures.len() > 10_000 {
            failures.clear();
        }
        let mut short: String = message.chars().take(300).collect();
        if short.trim().is_empty() {
            short = "预览生成失败".to_string();
        }
        failures.insert(
            id,
            FailureInfo {
                at: Instant::now(),
                message: short,
            },
        );
    }

    /// 失败冷却期内返回失败原因；force=true 时忽略冷却重新尝试。
    fn recent_failure(&self, id: i64, force: bool) -> Option<String> {
        if force || self.config.proxy_fail_cooldown_secs == 0 {
            return None;
        }
        let failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let info = failures.get(&id)?;
        let cooldown = std::time::Duration::from_secs(self.config.proxy_fail_cooldown_secs);
        (info.at.elapsed() < cooldown).then(|| info.message.clone())
    }

    /// 当前正在生成代理的任务数（优雅退出等待用）。
    pub fn active_count(&self) -> usize {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// 幂等触发代理生成。返回当前 ViewState（ready / pending / failed）。
    /// force=true 时忽略失败冷却重新生成（前端手动"重试"按钮）。
    pub fn ensure_started(
        self: &Arc<Self>,
        row: &MediaRow,
        force: bool,
    ) -> Result<ViewState, AppError> {
        if !needs_proxy(row) {
            return Ok(ViewState::Ready);
        }
        if is_current_proxy(row)
            && let Some(rel) = &row.proxy_path
            && self.config.data_dir.join(rel).is_file()
        {
            self.clear_failure(row.id);
            return Ok(ViewState::Ready);
        }
        if let Some(message) = self.recent_failure(row.id, force) {
            return Ok(ViewState::Failed(message));
        }
        {
            let mut tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner());
            if tasks.contains(&row.id) {
                return Ok(ViewState::Pending);
            }
            tasks.insert(row.id);
        }
        self.set_progress(row.id, 0);
        tracing::info!(media_id = row.id, kind = %row.kind, path = %row.path, "开始生成显示代理");
        let service = Arc::clone(self);
        let row = row.clone();
        tokio::spawn(async move {
            let runner = Arc::clone(&service);
            let row_for_task = row.clone();
            let handle = tokio::spawn(async move { runner.generate(&row_for_task).await });
            let result = match handle.await {
                Ok(res) => res,
                Err(join_err) => Err(anyhow::anyhow!("代理生成任务异常终止：{join_err}")),
            };
            match result {
                Ok(rel) => {
                    if let Err(e) = service.media_repo.set_proxy_path(row.id, Some(&rel)).await {
                        tracing::warn!("保存代理路径失败 media {}：{e}", row.id);
                        service.record_failure(row.id, "保存代理结果失败");
                    } else {
                        service.clear_failure(row.id);
                        tracing::info!(media_id = row.id, proxy = %rel, "显示代理生成完成");
                        // 清理旧版本缓存（v2 升级或历史残留）
                        if let Some(old) = row.proxy_path.as_deref()
                            && old != rel
                        {
                            service.remove_cached(Some(old)).await;
                        }
                        // 超过缓存上限时按最旧访问/写入时间清理
                        service.enforce_cache_limit().await;
                    }
                }
                Err(e) => {
                    let detail = format!("{e:#}");
                    tracing::warn!(media_id = row.id, error = %detail, "生成显示代理失败");
                    service.record_failure(row.id, &detail);
                }
            }
            service
                .progress
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&row.id);
            let mut tasks = service.tasks.lock().unwrap_or_else(|e| e.into_inner());
            tasks.remove(&row.id);
        });
        Ok(ViewState::Pending)
    }

    async fn generate(&self, row: &MediaRow) -> anyhow::Result<String> {
        let _timing_step = crate::timing::Step::new("service::proxy::generate");
        // 视频与 HEIC 需要 ffmpeg；普通大图用 image crate 缩放即可，没有 ffmpeg 也能生成
        let needs_ffmpeg = row.kind == "video" || needs_photo_proxy(&row.path);
        if needs_ffmpeg && !self.ffmpeg.has_ffmpeg() {
            anyhow::bail!("没有可用的 ffmpeg");
        }
        let _permit = match self.semaphore.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                tracing::info!(media_id = row.id, "显示代理转码排队等待");
                self.semaphore
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| anyhow::anyhow!("代理转码队列已关闭"))?
            }
        };
        if self.config.min_free_bytes > 0 {
            let free = crate::service::upload::free_space_bytes(&self.config.media_dir);
            if free != u64::MAX && free < self.config.min_free_bytes {
                anyhow::bail!("磁盘剩余空间不足，跳过代理转码");
            }
        }
        let src = self.config.media_dir.join(&row.path);
        if !src.is_file() {
            anyhow::bail!("源文件不存在：{}", src.display());
        }
        let rel = proxy_rel_path(row.id, &row.kind);
        let out = self.config.data_dir.join(&rel);
        if let Some(parent) = out.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .context("创建代理目录失败")?;
        }
        if row.kind == "video" {
            let tmp = out.with_extension("tmp.mp4");
            let _ = tokio::fs::remove_file(&tmp).await;
            let progress_map = self.progress.clone();
            let media_id = row.id;
            let on_progress: Arc<dyn Fn(u8) + Send + Sync> = Arc::new(move |pct| {
                progress_map
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(media_id, pct);
            });
            if let Err(e) = self
                .ffmpeg
                .transcode_preview_video_progress(&src, &tmp, 1800, row.duration_ms, on_progress)
                .await
            {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(anyhow::Error::new(e).context("视频转码失败"));
            }
            tokio::fs::rename(&tmp, &out)
                .await
                .context("重命名代理文件失败")?;
            return Ok(rel);
        }

        self.set_progress(row.id, 30);
        let tmp = out.with_extension("tmp.jpg");
        let _ = tokio::fs::remove_file(&tmp).await;
        if needs_photo_proxy(&row.path) {
            // HEIC 必须分两步：先不带滤镜解码（tile grid 需要复杂滤镜图），再缩放。
            let full = out.with_extension("full.jpg");
            let _ = tokio::fs::remove_file(&full).await;
            if let Err(e) = self.ffmpeg.decode_photo_to_jpeg(&src, &full).await {
                let _ = tokio::fs::remove_file(&full).await;
                return Err(anyhow::Error::new(e).context("解码照片失败"));
            }
            let full_owned = full.clone();
            let tmp_owned = tmp.clone();
            let resized = tokio::task::spawn_blocking(move || {
                thumbnail::resize_file_to_jpeg(&full_owned, &tmp_owned, PHOTO_PROXY_MAX_EDGE, 86)
            })
            .await
            .context("缩放照片任务异常");
            let _ = tokio::fs::remove_file(&full).await;
            let resized = resized?;
            if let Err(e) = resized {
                let _ = tokio::fs::remove_file(&tmp).await;
                anyhow::bail!("{e}");
            }
        } else {
            // 普通大图（JPEG / PNG / WebP…）：image crate 直接解码 → 按 EXIF 方向转正 → 缩到 2560
            let src_owned = src.clone();
            let tmp_owned = tmp.clone();
            let resized = tokio::task::spawn_blocking(move || {
                let orientation = crate::service::metadata::read_photo_meta(&src_owned).orientation;
                thumbnail::make_display_jpeg(
                    &src_owned,
                    &tmp_owned,
                    orientation,
                    PHOTO_PROXY_MAX_EDGE,
                    86,
                )
            })
            .await
            .context("缩放照片任务异常");
            let resized = resized?;
            if let Err(e) = resized {
                let _ = tokio::fs::remove_file(&tmp).await;
                anyhow::bail!("{e}");
            }
        }
        self.set_progress(row.id, 90);
        if !tmp.is_file() {
            anyhow::bail!("没有产出代理文件");
        }
        tokio::fs::rename(&tmp, &out)
            .await
            .context("重命名代理文件失败")?;
        Ok(rel)
    }
}

mod cache;
#[cfg(test)]
mod tests;
