//! 上传路径规整与文件头魔数校验（纯函数）。

use std::path::Path;

use crate::error::AppError;
use crate::service::scanner::{PHOTO_EXTS, VIDEO_EXTS};

/// Windows 保留设备名（不区分大小写，带任意扩展名也算）：sanitize 时加前缀避免落盘失败。
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    WINDOWS_RESERVED.contains(&stem.as_str())
}

/// 把单个路径段清理成安全文件名：替换 Windows 非法字符/控制字符、去首尾空白和点。
fn sanitize_segment(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        return None;
    }
    // 控制长度（保留扩展名更好，但一般文件名不会超）
    let mut chars: Vec<char> = cleaned.chars().collect();
    let out = if chars.len() > 120 {
        let ext = Path::new(cleaned)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let keep = 120usize.saturating_sub(ext.chars().count());
        chars.truncate(keep);
        let mut s: String = chars.into_iter().collect();
        s.push_str(&ext);
        s
    } else {
        cleaned.to_string()
    };
    if out.is_empty() {
        return None;
    }
    if is_windows_reserved(&out) {
        Some(format!("_{out}"))
    } else {
        Some(out)
    }
}

fn is_media_ext(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    PHOTO_EXTS.contains(&ext.as_str()) || VIDEO_EXTS.contains(&ext.as_str())
}

/// 校验并规整上传的相对路径。
/// - `preferred`（来自文件夹上传的相对路径 / 客户端给的 path）优先；没有则用原始文件名放进 uploads/日期/
/// - 返回 (规范化后的相对路径（未处理重名）, 规范化后的文件名)
pub fn normalize_rel_path(
    preferred: Option<&str>,
    original_name: &str,
    date_folder: &str,
) -> Result<(String, String), AppError> {
    let raw = preferred
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(original_name);
    let raw = raw.replace('\\', "/");
    if raw.starts_with('/') || raw.starts_with("~/") {
        return Err(AppError::BadRequest("不支持绝对路径".to_string()));
    }
    let mut parts: Vec<String> = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(AppError::BadRequest("路径里不能包含 ..".to_string()));
        }
        if seg.starts_with('.') {
            return Err(AppError::BadRequest("不支持隐藏文件或隐藏目录".to_string()));
        }
        let clean = sanitize_segment(seg)
            .ok_or_else(|| AppError::BadRequest("文件名不合法".to_string()))?;
        parts.push(clean);
    }
    if parts.is_empty() {
        return Err(AppError::BadRequest("文件名为空".to_string()));
    }
    let file_name = parts
        .pop()
        .ok_or_else(|| AppError::BadRequest("文件名为空".to_string()))?;
    if !is_media_ext(&file_name) {
        return Err(AppError::BadRequest(format!(
            "不支持的文件类型：{file_name}（只支持常见照片/视频格式）"
        )));
    }
    let mut rel_parts: Vec<String> = Vec::new();
    if preferred.map(str::trim).filter(|s| !s.is_empty()).is_some() {
        rel_parts.extend(parts);
    } else {
        rel_parts.push("uploads".to_string());
        rel_parts.push(date_folder.to_string());
    }
    let rel = if rel_parts.is_empty() {
        file_name.clone()
    } else {
        format!("{}/{}", rel_parts.join("/"), file_name)
    };
    Ok((rel, file_name))
}

/// 用 UUIDv7 生成落盘文件名，保留原扩展名（按时间有序、避免重名）。
pub(super) fn uuid_file_name(original_file_name: &str) -> String {
    let ext = Path::new(original_file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    format!("{}{ext}", uuid::Uuid::now_v7())
}

/// 根据扩展名校验文件头魔数，拦截扩展名伪装成媒体的文件。
pub fn media_magic_ok(file_name: &str, head: &[u8]) -> bool {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => head.starts_with(&[0xFF, 0xD8, 0xFF]),
        "png" => head.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "webp" => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP",
        "bmp" => head.starts_with(b"BM"),
        "tif" | "tiff" => {
            head.starts_with(&[0x49, 0x49, 0x2A, 0x00])
                || head.starts_with(&[0x4D, 0x4D, 0x00, 0x2A])
        }
        "heic" | "heif" => head.len() >= 12 && &head[4..8] == b"ftyp",
        "mp4" | "m4v" | "mov" | "3gp" => {
            head.len() >= 8
                && matches!(
                    &head[4..8],
                    b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip"
                )
        }
        "webm" | "mkv" => head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        "avi" => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"AVI ",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_single_and_folder_paths() {
        let (rel, name) = normalize_rel_path(None, "IMG_0001.HEIC", "2026-12-15").unwrap();
        assert_eq!(rel, "uploads/2026-12-15/IMG_0001.HEIC");
        assert_eq!(name, "IMG_0001.HEIC");
        let (rel, name) =
            normalize_rel_path(Some("2024/旅行/a.jpg"), "a.jpg", "2026-12-15").unwrap();
        assert_eq!(rel, "2024/旅行/a.jpg");
        assert_eq!(name, "a.jpg");
        // 客户端传来的 path 优先于原始文件名
        let (rel, _) = normalize_rel_path(Some("folder/x.MOV"), "blob", "2026-12-15").unwrap();
        assert_eq!(rel, "folder/x.MOV");
    }

    #[test]
    fn rejects_unsafe_or_unsupported() {
        assert!(normalize_rel_path(Some("../evil.jpg"), "x.jpg", "d").is_err());
        assert!(normalize_rel_path(Some("/abs/a.jpg"), "x.jpg", "d").is_err());
        assert!(normalize_rel_path(Some(".git/a.jpg"), "x.jpg", "d").is_err());
        assert!(normalize_rel_path(None, "notes.txt", "d").is_err());
        assert!(normalize_rel_path(None, "", "d").is_err());
    }

    #[test]
    fn sanitizes_illegal_characters() {
        let (rel, name) = normalize_rel_path(None, "my:photo?.jpg", "d").unwrap();
        assert_eq!(name, "my_photo_.jpg");
        assert_eq!(rel, "uploads/d/my_photo_.jpg");
    }

    #[test]
    fn sanitizes_windows_reserved_names() {
        let (_, name) = normalize_rel_path(None, "CON.jpg", "d").unwrap();
        assert_eq!(name, "_CON.jpg");
        let (_, name) = normalize_rel_path(None, "lpt1.png", "d").unwrap();
        assert_eq!(name, "_lpt1.png");
        let (_, name) = normalize_rel_path(None, "CONSOLE.jpg", "d").unwrap();
        assert_eq!(name, "CONSOLE.jpg");
    }

    #[test]
    fn generates_uuidv7_file_names() {
        let name = uuid_file_name("IMG_0001.JPG");
        assert!(name.ends_with(".JPG"), "{name}");
        let stem = name.strip_suffix(".JPG").unwrap();
        let id = uuid::Uuid::parse_str(stem).unwrap();
        assert_eq!(id.get_version_num(), 7);
        let noext = uuid_file_name("noext");
        assert_eq!(uuid::Uuid::parse_str(&noext).unwrap().get_version_num(), 7);
    }

    #[test]
    fn validates_magic_bytes() {
        assert!(media_magic_ok("a.jpg", &[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(!media_magic_ok("a.jpg", b"not a jpeg"));
        assert!(media_magic_ok(
            "a.png",
            &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
        ));
        let mut mp4 = vec![0u8; 12];
        mp4[4..8].copy_from_slice(b"ftyp");
        assert!(media_magic_ok("clip.mp4", &mp4));
        assert!(media_magic_ok("IMG_0001.HEIC", &mp4));
        assert!(!media_magic_ok("notes.txt", b"hello"));
        assert!(!media_magic_ok("empty.jpg", &[]));
    }
}
