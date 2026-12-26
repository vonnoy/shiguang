//! 缩略图生成：照片优先走 image crate，失败或视频交给 FfmpegClient 取帧。

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageEncoder, Rgb, RgbImage};
use thiserror::Error;
use tokio::sync::Semaphore;

use crate::client::ffmpeg::{FfmpegClient, FfmpegError};

/// 缩略图生成错误。
#[derive(Debug, Error)]
pub enum ThumbnailError {
    #[error("创建缩略图目录失败：{0}")]
    CreateDir(#[source] std::io::Error),
    #[error(transparent)]
    Ffmpeg(#[from] FfmpegError),
    #[error("缩放照片任务异常：{0}")]
    Join(#[source] tokio::task::JoinError),
    #[error("重命名缩略图失败：{0}")]
    Rename(#[source] std::io::Error),
    #[error("{0}")]
    Image(String),
}

/// 缩略图最长边（像素）。时间轴卡片按正方形裁切显示，480 足够清晰又不浪费流量。
pub const THUMB_MAX_EDGE: u32 = 480;

/// 响应式缩略图档位（`/api/media/{id}/thumb?w=320|640|1280`）。
/// 扫描时只生成默认 480 档；这些大 / 小档位按需在第一次被请求时生成（懒生成，不动存量文件）。
pub const THUMB_WIDTHS: [u32; 3] = [320, 640, 1280];

/// 解析 `?w=` 参数：只接受白名单档位，其它（缺失 / 非法 / 超大）返回 `None`（走默认 480 缩略图）。
pub fn parse_thumb_width(raw: Option<&str>) -> Option<u32> {
    let w = raw?.trim().parse::<u32>().ok()?;
    THUMB_WIDTHS.contains(&w).then_some(w)
}

/// 某一档位缩略图的相对路径（相对数据目录）：`thumbs/{id%256}/{id}@{w}.jpg`。
/// 默认 480 档仍沿用数据库里的 `thumb_path`（扫描时生成），档位文件按命名约定存在即用。
pub fn tier_thumb_rel_path(id: i64, width: u32) -> String {
    format!("thumbs/{}/{id}@{width}.jpg", id.rem_euclid(256))
}

/// 单张照片解码的安全上限：防超大像素图 / 解压炸弹一次占用过多内存。
const MAX_DECODE_EDGE: u32 = 20_000;
const MAX_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
/// 同时进行的照片缩略图解码数量上限（按需生成与扫描共用）。
const MAX_CONCURRENT_DECODES: usize = 4;
const JPEG_QUALITY: u8 = 80;

/// 同一媒体同一档位的生成锁表（singleflight：并发请求只生成一次）。
/// key = (媒体 id, 最长边像素)：默认 480 档与 320/640/1280 档各自独立生成。
type ThumbLockMap = Mutex<HashMap<(i64, u32), Arc<tokio::sync::Mutex<()>>>>;

/// 缩略图服务：照片走 image crate，失败或视频交给 FfmpegClient 取帧。
pub struct ThumbnailService {
    ffmpeg: Arc<FfmpegClient>,
    locks: ThumbLockMap,
    /// 解码并发预算：避免多张超大图同时解码吃光内存
    decode_slots: Arc<Semaphore>,
}

impl ThumbnailService {
    pub fn new(ffmpeg: Arc<FfmpegClient>) -> Self {
        Self {
            ffmpeg,
            locks: Mutex::new(HashMap::new()),
            decode_slots: Arc::new(Semaphore::new(MAX_CONCURRENT_DECODES)),
        }
    }

    /// 带 per-media 互斥锁的生成入口（默认 480 档）：同一 id 的并发调用串行，后来的直接复用已生成结果。
    pub async fn generate_for(
        &self,
        media_id: i64,
        kind: &str,
        src: &Path,
        orientation: u16,
        out: &Path,
    ) -> Result<(), ThumbnailError> {
        self.generate_locked(media_id, THUMB_MAX_EDGE, kind, src, orientation, out)
            .await
    }

    /// 响应式档位（320 / 640 / 1280）：与默认档相同的 singleflight 与解码预算，只是输出尺寸不同。
    #[allow(clippy::too_many_arguments)]
    pub async fn generate_for_tier(
        &self,
        media_id: i64,
        width: u32,
        kind: &str,
        src: &Path,
        orientation: u16,
        out: &Path,
    ) -> Result<(), ThumbnailError> {
        self.generate_locked(media_id, width, kind, src, orientation, out)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn generate_locked(
        &self,
        media_id: i64,
        max_edge: u32,
        kind: &str,
        src: &Path,
        orientation: u16,
        out: &Path,
    ) -> Result<(), ThumbnailError> {
        let _timing_step = crate::timing::Step::new("service::thumbnail::generate_for");
        let key = (media_id, max_edge);
        let lock = {
            let mut map = self.locks.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(key)
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = lock.lock().await;
        if out.is_file() {
            return Ok(());
        }
        let result = self.generate(kind, src, orientation, out, max_edge).await;
        drop(_guard);
        drop(lock);
        let mut map = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get(&key)
            && Arc::strong_count(existing) == 1
        {
            map.remove(&key);
        }
        result
    }

    /// 生成缩略图写到 `out`（JPEG），最长边 `max_edge`（默认档 480，响应式档位 320/640/1280）。
    /// 照片先试 image crate；失败（例如 HEIC）或视频用 ffmpeg 取第 0 秒一帧。
    pub async fn generate(
        &self,
        kind: &str,
        src: &Path,
        orientation: u16,
        out: &Path,
        max_edge: u32,
    ) -> Result<(), ThumbnailError> {
        let _timing_step = crate::timing::Step::new("service::thumbnail::generate");
        if let Some(parent) = out.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(ThumbnailError::CreateDir)?;
        }

        if kind == "photo" && (1..=8).contains(&orientation) {
            let src_owned = src.to_path_buf();
            let out_owned = out.to_path_buf();
            let decoded = {
                let _slot = self.decode_slots.clone().acquire_owned().await.ok();
                tokio::task::spawn_blocking(move || {
                    make_photo_thumb(&src_owned, orientation, &out_owned, max_edge)
                })
                .await
            };
            match decoded {
                Ok(Ok(())) => return Ok(()),
                Ok(Err(err)) => {
                    tracing::debug!("image crate 生成缩略图失败（{err}），尝试 ffmpeg 兜底");
                }
                Err(join_err) => tracing::warn!("缩略图任务异常：{join_err}"),
            }
        }

        if !self.ffmpeg.has_ffmpeg() {
            return Err(FfmpegError::Unavailable.into());
        }
        if kind == "photo" {
            self.make_ffmpeg_photo_thumb(src, out, max_edge).await
        } else {
            self.make_ffmpeg_thumb(src, out, max_edge).await
        }
    }

    /// 照片（例如多格拼接的 iPhone HEIC）用 ffmpeg 兜底：
    /// 分两步——先不带任何滤镜解码成一张完整 JPEG（HEIC tile grid 在 ffmpeg 内部需要自动组装复杂滤镜图，
    /// 再指定简单 `-vf` 会报 "Simple and complex filtering cannot be used together"），
    /// 再用 image crate 缩放写缩略图。
    async fn make_ffmpeg_photo_thumb(
        &self,
        src: &Path,
        out: &Path,
        max_edge: u32,
    ) -> Result<(), ThumbnailError> {
        let _timing_step = crate::timing::Step::new("service::thumbnail::make_ffmpeg_photo_thumb");
        let full = tmp_sibling(out, ".full.jpg");
        let _ = tokio::fs::remove_file(&full).await;
        if let Err(e) = self.ffmpeg.decode_photo_to_jpeg(src, &full).await {
            let _ = tokio::fs::remove_file(&full).await;
            return Err(e.into());
        }
        let full_owned = full.clone();
        let out_owned = out.to_path_buf();
        let resized = tokio::task::spawn_blocking(move || {
            resize_file_to_jpeg(&full_owned, &out_owned, max_edge, JPEG_QUALITY)
        })
        .await
        .map_err(ThumbnailError::Join)?;
        let _ = tokio::fs::remove_file(&full).await;
        resized.map_err(ThumbnailError::Image)
    }

    /// 用 ffmpeg 取一帧生成缩略图（视频首帧 / HEIC 等 image crate 不支持的图片）。
    async fn make_ffmpeg_thumb(
        &self,
        src: &Path,
        out: &Path,
        max_edge: u32,
    ) -> Result<(), ThumbnailError> {
        let _timing_step = crate::timing::Step::new("service::thumbnail::make_ffmpeg_thumb");
        let tmp = tmp_sibling(out, ".tmp.jpg");
        let _ = tokio::fs::remove_file(&tmp).await;
        if let Err(e) = self
            .ffmpeg
            .extract_thumbnail_frame(src, &tmp, max_edge)
            .await
        {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.into());
        }
        tokio::fs::rename(&tmp, out)
            .await
            .map_err(ThumbnailError::Rename)
    }
}

/// 把任意能被 image crate 解码的图片等比缩放到最长边 max_edge 并写成 JPEG（阻塞）。
/// 先写临时文件再 rename，HTTP 永远读不到半截缩略图。
pub fn resize_file_to_jpeg(
    src: &Path,
    out: &Path,
    max_edge: u32,
    quality: u8,
) -> Result<(), String> {
    let mut reader = image::ImageReader::open(src)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    reader.limits(decode_limits());
    let img = reader.decode().map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let resized = if w.max(h) > max_edge {
        img.thumbnail(max_edge, max_edge)
    } else {
        img
    };
    encode_jpeg_atomic(&resized, out, quality)
}

/// 图片解码上限：限制宽高与峰值内存，防超大像素图 / 解压炸弹。
fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODE_EDGE);
    limits.max_image_height = Some(MAX_DECODE_EDGE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    limits
}

/// 解码 → 按 EXIF 方向转正 → 等比缩到最长边 max_edge → 写成 JPEG（阻塞）。
/// 缩略图与「大图显示代理」共用此流程；小图不放大，避免糊。
pub fn make_display_jpeg(
    src: &Path,
    out: &Path,
    orientation: u16,
    max_edge: u32,
    quality: u8,
) -> Result<(), String> {
    let mut reader = image::ImageReader::open(src)
        .map_err(|e| e.to_string())?
        .with_guessed_format() // 按文件头魔数判断格式，不信任扩展名
        .map_err(|e| e.to_string())?;
    reader.limits(decode_limits());
    let mut img = reader.decode().map_err(|e| e.to_string())?;
    if let Some(o) = Orientation::from_exif(orientation as u8) {
        img.apply_orientation(o);
    }
    let (w, h) = (img.width(), img.height());
    let resized = if w.max(h) > max_edge {
        img.thumbnail(max_edge, max_edge)
    } else {
        img
    };
    encode_jpeg_atomic(&resized, out, quality)
}

/// 照片缩略图（阻塞）。先按 EXIF 方向转正，再等比缩小，统一存成 JPEG。
fn make_photo_thumb(src: &Path, orientation: u16, out: &Path, max_edge: u32) -> Result<(), String> {
    make_display_jpeg(src, out, orientation, max_edge, JPEG_QUALITY)
}

fn encode_jpeg_atomic(img: &DynamicImage, out: &Path, quality: u8) -> Result<(), String> {
    // JPEG 不支持透明通道：带 alpha 的图先合成到白底（直接丢 alpha 会让透明区域变黑）
    let rgb = if img.color().has_alpha() {
        flatten_on_white(&img.to_rgba8())
    } else {
        img.to_rgb8()
    };
    let tmp = tmp_sibling(out, ".tmp");
    {
        let file = File::create(&tmp).map_err(|e| format!("创建临时缩略图失败：{e}"))?;
        let mut writer = BufWriter::new(file);
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, quality);
        encoder
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                ExtendedColorType::Rgb8,
            )
            .map_err(|e| format!("编码 JPEG 失败：{e}"))?;
        writer.flush().map_err(|e| format!("写入缩略图失败：{e}"))?;
    }
    // 先写 .tmp 再 rename：HTTP 永远读不到写了一半的缩略图
    fs::rename(&tmp, out).map_err(|e| format!("重命名缩略图失败：{e}"))
}

/// 把 RGBA 图像按 alpha 合成到纯白背景，输出 RGB（透明区域变为白色）。
fn flatten_on_white(rgba: &image::RgbaImage) -> RgbImage {
    let mut rgb = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as u32;
        let blend = |c: u8| -> u8 { ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8 };
        rgb.put_pixel(x, y, Rgb([blend(px[0]), blend(px[1]), blend(px[2])]));
    }
    rgb
}

fn tmp_sibling(out: &Path, suffix: &str) -> PathBuf {
    let mut name = out
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    out.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_png_is_flattened_on_white() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("t.png");
        let out = dir.path().join("t.jpg");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 0]))
            .save(&src)
            .unwrap();
        resize_file_to_jpeg(&src, &out, 480, 80).unwrap();
        let decoded = image::open(&out).unwrap().to_rgb8();
        let p = decoded.get_pixel(0, 0);
        assert!(
            p[0] > 245 && p[1] > 245 && p[2] > 245,
            "透明像素应合成为白色，实际 {p:?}"
        );
        // 不透明红色保持红色
        let src2 = dir.path().join("r.png");
        let out2 = dir.path().join("r.jpg");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 20, 20, 255]))
            .save(&src2)
            .unwrap();
        resize_file_to_jpeg(&src2, &out2, 480, 90).unwrap();
        let p2 = *image::open(&out2).unwrap().to_rgb8().get_pixel(0, 0);
        assert!(p2[0] > 170 && p2[1] < 70, "不透明红色应保持，实际 {p2:?}");
    }
}
