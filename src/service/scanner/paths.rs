//! 扫描路径规则：扩展名白名单、跳过目录、前端目录识别与文件收集。

use std::path::{Path, PathBuf};

#[allow(dead_code)]
const SKIP_DIR_NAMES: &[&str] = &[
    "node_modules",
    "target",
    "__pycache__",
    "bower_components",
    "$recycle.bin",
    "system volume information",
];

pub const PHOTO_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif",
];
pub const VIDEO_EXTS: &[&str] = &["mp4", "mov", "m4v", "webm", "mkv", "avi", "3gp"];

use walkdir::WalkDir;

/// 按扩展名判断媒体类型。不在白名单里的文件一律忽略。
pub fn kind_for(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if PHOTO_EXTS.contains(&ext.as_str()) {
        Some("photo")
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        Some("video")
    } else {
        None
    }
}

/// 目录名是否在黑名单里：点开头的隐藏目录（.git / .claude …）+ 依赖/构建垃圾目录（node_modules / target …）。
/// 文件监听（watcher.rs）也复用这个判断，保证"扫描跳过什么"和"监听忽略什么"口径一致。
pub fn is_skipped_dir_name(name: &str) -> bool {
    name.starts_with('.')
        || SKIP_DIR_NAMES
            .iter()
            .any(|s| *s == name.to_ascii_lowercase())
}

/// 这个目录是不是拾光自己的前端源码目录（vite.config.ts + package.json name=shiguang-web）。
pub fn is_frontend_project_dir(dir: &Path) -> bool {
    if !dir.join("vite.config.ts").is_file() {
        return false;
    }
    std::fs::read_to_string(dir.join("package.json"))
        .map(|s| s.contains("\"shiguang-web\""))
        .unwrap_or(false)
}

/// 这个目录要不要整个跳过？
/// - 顶层媒体目录本身永远不跳过（哪怕它自己叫 data 或 .photos）
/// - 点开头的隐藏目录：.git / .claude / .vscode …
/// - 依赖/构建垃圾目录：node_modules / target / __pycache__ …
/// - 数据目录（里面是数据库和缩略图缓存，绝不能当媒体扫进来）
/// - 项目里的前端目录 `web/dist`、`web/public`；以及整个 `web/` 前端项目目录（避免 web/uploads 等也算媒体）
fn should_skip_dir(entry: &walkdir::DirEntry, media_dir: &Path, data_dir: &Path) -> bool {
    if entry.depth() == 0 {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    if is_skipped_dir_name(&name) {
        return true;
    }
    // 前端目录：按相对媒体目录的路径判断（web/dist、web/public 及任意嵌套的同名结构；
    // 媒体目录本身就是 web/ 时也跳过它的 dist/public）
    let rel = relative_path(media_dir, entry.path());
    if is_skipped_relative_in_media_dir(media_dir, &rel) {
        return true;
    }
    // 如果媒体目录是项目根，整个 web/（前端源码/build/缓存）都跳过，不只是 dist/public
    if entry.file_type().is_dir()
        && name.eq_ignore_ascii_case("web")
        && is_frontend_project_dir(entry.path())
    {
        return true;
    }
    // 数据目录按规范化路径比较（Windows 下两边都带 \\?\ 前缀，能正确判等）
    if let Ok(canon) = entry.path().canonicalize()
        && canon == data_dir
    {
        return true;
    }
    false
}

/// 路径里是否包含 `web/dist` 或 `web/public` 这两级目录（相对媒体目录，大小写不敏感）。
/// 扫描器和文件监听共用这个判断，保证"扫描跳过"和"监听忽略"口径一致；
/// 媒体目录就是项目根目录时，前端构建产物和网站图标不会进入时间轴。
pub fn is_skipped_media_relative_path(rel: &str) -> bool {
    let cleaned = rel.replace('\\', "/");
    let segs: Vec<String> = cleaned
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    segs.windows(2)
        .any(|w| w[0] == "web" && (w[1] == "dist" || w[1] == "public"))
}

/// 媒体目录本身是否就是前端目录 `web`（末级目录名大小写不敏感）。
pub fn is_web_root(media_dir: &Path) -> bool {
    media_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("web"))
        .unwrap_or(false)
}

/// 结合媒体目录判断相对路径是否属于要跳过的前端目录：
/// 媒体目录是项目根时跳过 `web/dist`、`web/public`；媒体目录本身就是 `web/` 时也跳过 `dist`、`public`。
pub fn is_skipped_relative_in_media_dir(media_dir: &Path, rel: &str) -> bool {
    if is_skipped_media_relative_path(rel) {
        return true;
    }
    if !is_web_root(media_dir) {
        return false;
    }
    let cleaned = rel.replace('\\', "/");
    cleaned
        .split('/')
        .find(|s| !s.is_empty())
        .map(|s| {
            let first = s.to_ascii_lowercase();
            first == "dist" || first == "public"
        })
        .unwrap_or(false)
}

/// 收集媒体目录下所有白名单扩展名的文件（阻塞 IO，放 spawn_blocking 里调）。
pub fn collect_media_files(media_dir: &Path, data_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(media_dir)
        .follow_links(false) // 不跟符号链接，避免环路
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && should_skip_dir(e, media_dir, data_dir)))
        .filter_map(|res| res.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| kind_for(e.path()).is_some())
        .map(|e| e.into_path())
        .collect();
    files.sort(); // 固定顺序：断点续跑时进度可预期
    files
}

/// 相对媒体目录的路径，统一用 `/` 分隔（存库用，跨平台一致）。
pub fn relative_path(media_dir: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(media_dir).unwrap_or(file);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_by_extension() {
        assert_eq!(kind_for(Path::new("a/b/IMG_0001.JPG")), Some("photo"));
        assert_eq!(kind_for(Path::new("clip.MOV")), Some("video"));
        assert_eq!(kind_for(Path::new("notes.txt")), None);
        assert_eq!(kind_for(Path::new("noext")), None);
    }

    #[test]
    fn skips_frontend_web_dirs() {
        assert!(is_skipped_media_relative_path("web/dist/favicon-32.png"));
        assert!(is_skipped_media_relative_path(
            "web/public/apple-touch-icon.png"
        ));
        assert!(is_skipped_media_relative_path("Web\\Dist\\a.png"));
        assert!(is_skipped_media_relative_path("project/web/public/x.jpg"));
        assert!(is_skipped_media_relative_path("web/dist"));
        assert!(!is_skipped_media_relative_path("web/other/a.jpg"));
        assert!(!is_skipped_media_relative_path("2024/web/a.jpg"));
        assert!(!is_skipped_media_relative_path("web.jpg"));
        assert!(!is_skipped_media_relative_path(
            "uploads/2026-12-15/web/public-ish/a.jpg"
        ));
        let web_root = Path::new("/project/web");
        assert!(is_skipped_relative_in_media_dir(
            web_root,
            "dist/favicon-32.png"
        ));
        assert!(is_skipped_relative_in_media_dir(
            web_root,
            "public/apple-touch-icon.png"
        ));
        assert!(!is_skipped_relative_in_media_dir(web_root, "uploads/a.jpg"));
        assert!(!is_skipped_relative_in_media_dir(
            Path::new("/project"),
            "dist/a.png"
        ));
        assert!(is_skipped_relative_in_media_dir(
            Path::new("/project"),
            "web/dist/favicon-32.png"
        ));
    }

    #[test]
    fn skips_entire_frontend_web_project() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let web = root.join("web");
        std::fs::create_dir_all(web.join("uploads/2026-12-15")).unwrap();
        std::fs::write(web.join("vite.config.ts"), "").unwrap();
        std::fs::write(web.join("package.json"), r#"{"name":"shiguang-web"}"#).unwrap();
        std::fs::write(web.join("uploads/2026-12-15/a.jpg"), b"x").unwrap();
        std::fs::write(root.join("keep.jpg"), b"x").unwrap();
        let files = collect_media_files(root, &root.join("data"));
        assert_eq!(files, vec![root.join("keep.jpg")]);
    }

    #[test]
    fn relative_path_uses_forward_slash() {
        let base = Path::new("/media");
        assert_eq!(
            relative_path(base, Path::new("/media/2024/trip/a.jpg")),
            "2024/trip/a.jpg"
        );
    }
}
