//! ffmpeg / ffprobe 客户端：所有外部媒体工具进程调用都集中在这里。
//!
//! 路径来自 `Config`；对外提供元数据探测、照片解码、取帧缩略图、预览视频转码四类操作。
//! 超时 / 启动失败 / 非零退出码统一返回 typed 的 `FfmpegError`。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::Semaphore;

use serde_json::Value;
use thiserror::Error;

use crate::config::Config;
use crate::service::video::{VideoMeta, parse_probe_json};

/// ffmpeg 进程调用错误。
#[derive(Debug, Error)]
pub enum FfmpegError {
    #[error("没有可用的 ffmpeg")]
    Unavailable,
    #[error("ffmpeg 执行超时（{0} 秒）")]
    Timeout(u64),
    #[error("启动 ffmpeg 失败：{0}")]
    Spawn(#[from] std::io::Error),
    #[error("ffmpeg 退出码 {code:?}：{stderr}")]
    Exit { code: Option<i32>, stderr: String },
    #[error("ffmpeg 没有产出文件")]
    NoOutput,
}

/// 预览视频转码参数（v4 代理规格）：H.264 High（level 由 x264 按分辨率自动选择）/
/// 30fps / 宽≤3840 高≤2160（4K UHD）/ AAC / faststart。
/// 不再固定 Main@4.0：1080p 输出自动落到 4.0/4.1，4K 输出自动到 5.1，兼顾清晰度与兼容性。
const PREVIEW_VIDEO_ARGS: &[&str] = &[
    "-c:v",
    "libx264",
    "-profile:v",
    "high",
    "-preset",
    "faster",
    "-crf",
    "21",
    "-pix_fmt",
    "yuv420p",
    "-vf",
    "scale=w='min(3840,iw)':h='min(2160,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,fps=30",
    "-c:a",
    "aac",
    "-b:a",
    "128k",
    "-movflags",
    "+faststart",
];

/// 同时运行的外部媒体进程上限：按 CPU 核数自动取 1~4，避免扫描 / 转码 / 取帧同时拉起
/// 过多 ffmpeg / ffprobe 把 CPU 和磁盘打满（低配机也不至于被拖垮）。
fn media_process_budget() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 4)
}

/// ffmpeg / ffprobe 客户端。
#[derive(Clone)]
pub struct FfmpegClient {
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    /// 全局媒体进程并发预算：扫描 ffprobe、缩略图取帧、代理转码共享
    budget: Arc<Semaphore>,
}

impl FfmpegClient {
    pub fn from_config(config: &Config) -> Self {
        Self {
            ffmpeg: config.ffmpeg.clone(),
            ffprobe: config.ffprobe.clone(),
            budget: Arc::new(Semaphore::new(media_process_budget())),
        }
    }

    pub fn new(ffmpeg: Option<PathBuf>, ffprobe: Option<PathBuf>) -> Self {
        Self {
            ffmpeg,
            ffprobe,
            budget: Arc::new(Semaphore::new(media_process_budget())),
        }
    }

    pub fn has_ffmpeg(&self) -> bool {
        self.ffmpeg.is_some()
    }

    pub fn has_ffprobe(&self) -> bool {
        self.ffprobe.is_some()
    }

    // ---------- ffprobe ----------

    /// 读取视频元数据（时长、宽高、编码、拍摄时间、容器 location 标签）。
    /// 失败返回 None，上层用文件 mtime 兜底。
    pub async fn probe(&self, file: &Path) -> Option<VideoMeta> {
        let json = self
            .run_ffprobe(
                &[
                    "-v",
                    "error",
                    "-print_format",
                    "json",
                    "-show_format",
                    "-show_streams",
                ],
                file,
                Duration::from_secs(20),
            )
            .await?;
        Some(parse_probe_json(&json))
    }

    /// 读取 HEIC Tile Grid 的完整尺寸（`-show_stream_groups`），失败返回 None。
    pub async fn probe_stream_group_size(&self, file: &Path) -> Option<(i64, i64)> {
        let json = self
            .run_ffprobe(
                &[
                    "-v",
                    "error",
                    "-print_format",
                    "json",
                    "-show_stream_groups",
                ],
                file,
                Duration::from_secs(10),
            )
            .await?;
        let comp = json.pointer("/stream_groups/0/components/0")?;
        let w = comp.get("width").and_then(|v| v.as_i64())?;
        let h = comp.get("height").and_then(|v| v.as_i64())?;
        (w > 0 && h > 0).then_some((w, h))
    }

    async fn run_ffprobe(&self, args: &[&str], file: &Path, timeout: Duration) -> Option<Value> {
        let ffprobe = self.ffprobe.as_deref()?;
        // 排队等待不计入探测超时
        let _permit = self.budget.acquire().await.ok()?;
        let output = tokio::time::timeout(
            timeout,
            tokio::process::Command::new(ffprobe)
                .args(args)
                .arg(file)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .ok()?
        .ok()?;
        if !output.status.success() {
            return None;
        }
        serde_json::from_slice(&output.stdout).ok()
    }

    // ---------- ffmpeg ----------

    /// 把照片（如 HEIC）解码成一张完整 JPEG；不传 `-vf`（HEIC tile grid 在 ffmpeg 内部需要复杂滤镜图）。
    pub async fn decode_photo_to_jpeg(
        &self,
        src: &Path,
        out_jpeg: &Path,
    ) -> Result<(), FfmpegError> {
        let mut args: Vec<OsString> = vec!["-y".into(), "-v".into(), "error".into(), "-i".into()];
        args.push(src.into());
        args.extend(
            ["-frames:v", "1", "-q:v", "2", "-update", "1"]
                .iter()
                .map(OsString::from),
        );
        args.push(out_jpeg.into());

        let output = self.run_ffmpeg(&args, 60).await?;
        check_exit(&output)?;
        if !out_jpeg.is_file() {
            return Err(FfmpegError::NoOutput);
        }
        Ok(())
    }

    /// 取一帧生成缩略图（视频首帧或 image crate 不支持的图片）；输出文件必须以 .jpg 结尾。
    /// 优先取第 1 秒（很多手机视频开头是黑场 / 淡入），短视频取不到时回退到第 0 帧。
    pub async fn extract_thumbnail_frame(
        &self,
        src: &Path,
        out_jpeg: &Path,
        max_edge: u32,
    ) -> Result<(), FfmpegError> {
        let scale = format!("scale=w='min({max_edge},iw)':h=-2");
        match self
            .extract_frame_at(src, out_jpeg, &scale, Some("1"))
            .await
        {
            Ok(()) => Ok(()),
            Err(FfmpegError::Unavailable) => Err(FfmpegError::Unavailable),
            Err(_) => {
                let _ = tokio::fs::remove_file(out_jpeg).await;
                self.extract_frame_at(src, out_jpeg, &scale, None).await
            }
        }
    }

    async fn extract_frame_at(
        &self,
        src: &Path,
        out_jpeg: &Path,
        scale: &str,
        seek_secs: Option<&str>,
    ) -> Result<(), FfmpegError> {
        let mut args: Vec<OsString> = vec!["-y".into(), "-v".into(), "error".into()];
        if let Some(seek) = seek_secs {
            // -ss 放在 -i 前：输入端快速定位，不必从头解码
            args.push("-ss".into());
            args.push(seek.into());
        }
        args.push("-i".into());
        args.push(src.into());
        args.extend(["-frames:v", "1", "-vf"].iter().map(OsString::from));
        args.push(scale.into());
        args.extend(["-q:v", "4", "-update", "1"].iter().map(OsString::from));
        args.push(out_jpeg.into());

        let output = self.run_ffmpeg(&args, 30).await?;
        check_exit(&output)?;
        if !out_jpeg.is_file() {
            return Err(FfmpegError::NoOutput);
        }
        Ok(())
    }

    /// 转码浏览器预览 MP4，直接写到 `out`（临时文件与原子改名由调用方负责）。
    pub async fn transcode_preview_video(
        &self,
        src: &Path,
        out: &Path,
        timeout_secs: u64,
    ) -> Result<(), FfmpegError> {
        let mut args: Vec<OsString> = vec!["-y".into(), "-v".into(), "error".into(), "-i".into()];
        args.push(src.into());
        args.extend(PREVIEW_VIDEO_ARGS.iter().map(OsString::from));
        args.push(out.into());

        let output = self.run_ffmpeg(&args, timeout_secs).await?;
        check_exit(&output)?;
        if !out.is_file() {
            return Err(FfmpegError::NoOutput);
        }
        Ok(())
    }

    /// 转码预览 MP4，并通过回调持续上报 0..=100 的进度百分比（-progress pipe:1）。
    pub async fn transcode_preview_video_progress(
        &self,
        src: &Path,
        out: &Path,
        timeout_secs: u64,
        duration_ms: Option<i64>,
        progress: Arc<dyn Fn(u8) + Send + Sync>,
    ) -> Result<(), FfmpegError> {
        let ffmpeg = self.ffmpeg.as_deref().ok_or(FfmpegError::Unavailable)?;
        // 全局并发预算（长转码期间一直持有，直到进程退出）
        let _permit = self.budget.acquire().await.ok();
        let mut args: Vec<OsString> = vec![
            "-y".into(),
            "-v".into(),
            "error".into(),
            "-i".into(),
            src.into(),
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
        ];
        args.extend(PREVIEW_VIDEO_ARGS.iter().map(OsString::from));
        args.push(out.into());

        let mut child = tokio::process::Command::new(ffmpeg)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let total_us = duration_ms.filter(|d| *d > 0).map(|d| d as f64 * 1000.0);
        let progress_cb = progress.clone();
        let out_task = tokio::spawn(async move {
            let Some(stdout) = stdout else { return };
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Some((key, val)) = line.split_once('=') else {
                    continue;
                };
                if !matches!(key.trim(), "out_time_us" | "out_time_ms") {
                    continue;
                }
                let Ok(us) = val.trim().parse::<f64>() else {
                    continue;
                };
                if let Some(total) = total_us {
                    let pct = ((us / total) * 100.0).clamp(0.0, 100.0) as u8;
                    progress_cb(pct);
                }
            }
        });
        let err_task = tokio::spawn(async move {
            let mut buf = String::new();
            if let Some(mut stderr) = stderr {
                let _ = stderr.read_to_string(&mut buf).await;
            }
            buf
        });

        let status =
            match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await {
                Ok(res) => res?,
                Err(_) => {
                    let _ = child.kill().await;
                    return Err(FfmpegError::Timeout(timeout_secs));
                }
            };
        let _ = out_task.await;
        let stderr = err_task.await.unwrap_or_default();
        if !status.success() {
            return Err(FfmpegError::Exit {
                code: status.code(),
                stderr: stderr.trim().to_string(),
            });
        }
        if !out.is_file() {
            return Err(FfmpegError::NoOutput);
        }
        progress(100);
        Ok(())
    }

    async fn run_ffmpeg(
        &self,
        args: &[OsString],
        timeout_secs: u64,
    ) -> Result<std::process::Output, FfmpegError> {
        let ffmpeg = self.ffmpeg.as_deref().ok_or(FfmpegError::Unavailable)?;
        // 排队等待不计入执行超时
        let _permit = self.budget.acquire().await.ok();
        let output = tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            tokio::process::Command::new(ffmpeg)
                .args(args)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| FfmpegError::Timeout(timeout_secs))??;
        Ok(output)
    }
}

fn check_exit(output: &std::process::Output) -> Result<(), FfmpegError> {
    if output.status.success() {
        return Ok(());
    }
    Err(FfmpegError::Exit {
        code: output.status.code(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}
