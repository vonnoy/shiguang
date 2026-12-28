//! 媒体目录监听（notify）：白名单媒体文件发生变化后，防抖合并并触发【增量扫描】。
//!
//! 事件处理分两类：
//! - 普通文件事件：收集受影响的路径（Create / Modify / Remove / Rename 的新旧路径），合并去重后
//!   交给 `ScannerService::ensure_scan_soon_paths`，只处理这些文件（新增 / 修改 / 删除 / 改名都覆盖）；
//! - 事件队列溢出 / 需要重扫（`event.need_rescan()`）：拿不到具体路径，退回全量扫描 `ensure_scan_soon`。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::Watcher;

use crate::config::Config;
use crate::service::scanner::{self, ScannerService, kind_for};

/// 事件防抖窗口：最后一次事件之后安静这么久才触发扫描
const DEBOUNCE_QUIET: Duration = Duration::from_millis(600);
/// 事件持续不断时最多攒这么久也必须触发
const DEBOUNCE_MAX: Duration = Duration::from_secs(3);

/// 监听线程 → 防抖任务 的消息。
enum WatchSignal {
    /// 受影响的媒体文件路径（重命名事件会同时带上旧路径与新路径）
    Paths(Vec<PathBuf>),
    /// 无法确定具体文件（事件队列溢出等），需要全量扫描
    RescanAll,
}

/// 把一条消息并入当前防抖窗口的收集结果。
fn absorb(signal: WatchSignal, paths: &mut HashSet<PathBuf>, rescan_all: &mut bool) {
    match signal {
        WatchSignal::RescanAll => *rescan_all = true,
        WatchSignal::Paths(p) => paths.extend(p),
    }
}

/// 媒体目录文件监听服务。
pub struct WatcherService {
    config: Arc<Config>,
    scanner: Arc<ScannerService>,
}

impl WatcherService {
    pub fn new(config: Arc<Config>, scanner: Arc<ScannerService>) -> Self {
        Self { config, scanner }
    }

    /// 启动监听。失败只返回 Err，由调用方决定是否降级（不影响手动扫描）。
    pub fn spawn(self: &Arc<Self>) -> anyhow::Result<()> {
        let media_dir = self.config.media_dir.clone();
        let data_dir = self.config.data_dir.clone();
        let scanner = Arc::clone(&self.scanner);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<WatchSignal>();

        let filter_media = media_dir.clone();
        let filter_data = data_dir.clone();
        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(event) = res else {
                    return;
                };
                // 事件队列溢出 / 监听器要求重扫：不知道具体改了哪些文件，只能全量扫描
                if event.need_rescan() {
                    let _ = tx.send(WatchSignal::RescanAll);
                    return;
                }
                let paths = relevant_paths(&event, &filter_media, &filter_data);
                if !paths.is_empty() {
                    let _ = tx.send(WatchSignal::Paths(paths));
                }
            })?;
        watcher.watch(&media_dir, notify::RecursiveMode::Recursive)?;

        // watcher 必须一直活着，drop 掉监听就失效：挪进独立线程永久 park（随进程退出而结束）
        std::thread::Builder::new()
            .name("shiguang-watcher".to_string())
            .spawn(move || {
                let _watcher = watcher;
                loop {
                    std::thread::park();
                }
            })?;

        // 防抖 + 触发扫描的异步任务：窗口内收集到的路径合并去重，安静后一次性交给扫描器
        tokio::spawn(async move {
            while let Some(first) = rx.recv().await {
                let deadline = tokio::time::Instant::now() + DEBOUNCE_MAX;
                let mut paths: HashSet<PathBuf> = HashSet::new();
                let mut rescan_all = false;
                absorb(first, &mut paths, &mut rescan_all);
                loop {
                    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    match tokio::time::timeout(remaining.min(DEBOUNCE_QUIET), rx.recv()).await {
                        Ok(Some(sig)) => absorb(sig, &mut paths, &mut rescan_all), // 还有新事件，继续等安静
                        Ok(None) => return, // 发送端没了（进程收尾）
                        Err(_) => break,    // 安静了，去扫描
                    }
                }
                if rescan_all {
                    tracing::info!("媒体目录有变化（无法定位到具体文件），触发全量扫描");
                    scanner.ensure_scan_soon();
                } else if !paths.is_empty() {
                    tracing::info!(files = paths.len(), "媒体目录有变化，触发增量扫描");
                    scanner.ensure_scan_soon_paths(paths.into_iter().collect());
                }
            }
        });

        tracing::debug!("文件监听已启动：{}", media_dir.display());
        Ok(())
    }
}

/// 从一条 notify 事件里挑出与媒体库相关的路径（新增 / 修改 / 删除 / 重命名都集中在这里判断）。
fn relevant_paths(event: &notify::Event, media_dir: &Path, data_dir: &Path) -> Vec<PathBuf> {
    // 打开/读取文件的 Access 事件不算变化
    if matches!(event.kind, notify::EventKind::Access(_)) {
        return Vec::new();
    }
    let data_norm = normalize_path(data_dir);
    let data_prefix = format!("{data_norm}/");
    let media_norm = normalize_path(media_dir);

    event
        .paths
        .iter()
        .filter(|path| is_relevant_path(path, media_dir, &media_norm, &data_norm, &data_prefix))
        .cloned()
        .collect()
}

/// 单个事件路径是否值得交给扫描器：
/// 必须是白名单媒体扩展名、位于媒体目录内、且不在数据目录 / 跳过目录 / 前端项目目录里。
fn is_relevant_path(
    path: &Path,
    media_dir: &Path,
    media_norm: &str,
    data_norm: &str,
    data_prefix: &str,
) -> bool {
    // 只关心白名单里的媒体扩展名（缩略图 .jpg 也在白名单里，所以下面还要排除数据目录）
    if kind_for(path).is_none() {
        return false;
    }
    let norm = normalize_path(path);
    // 数据目录里的文件（数据库、缩略图缓存）导致的写入一律忽略
    if norm == data_norm || norm.starts_with(data_prefix) {
        return false;
    }
    // 必须位于媒体目录下
    let Some(rel) = norm
        .strip_prefix(media_norm)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    // 前端构建产物 / 网站图标目录（web/dist、web/public）里的图片不触发扫描
    if scanner::is_skipped_relative_in_media_dir(media_dir, rel) {
        return false;
    }
    // 项目根下的整个 web 前端项目目录（含 web/uploads 等）也不触发扫描
    {
        let parts: Vec<&str> = rel.split('/').collect();
        let mut acc = media_dir.to_path_buf();
        for seg in parts.iter().take(parts.len().saturating_sub(1)) {
            acc.push(seg);
            if seg.eq_ignore_ascii_case("web") && scanner::is_frontend_project_dir(&acc) {
                return false;
            }
        }
    }
    // 路径中间的目录段不能是跳过目录（.git / node_modules / target 等）
    if let Some((dirs, _file)) = rel.rsplit_once('/')
        && dirs.split('/').any(scanner::is_skipped_dir_name)
    {
        return false;
    }
    true
}

/// 统一成小写、正斜杠、去掉 Windows `\\?\` 前缀的字符串，方便比较（Windows 路径不区分大小写）。
fn normalize_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, ModifyKind, RenameMode};
    use notify::{Event, EventKind};

    fn ev(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(path.into())
    }

    fn is_relevant(event: &Event, media: &Path, data: &Path) -> bool {
        !relevant_paths(event, media, data).is_empty()
    }

    #[test]
    fn ignores_non_media_access_and_data_dir() {
        let media = Path::new("/home/me/photos");
        let data = Path::new("/home/me/photos/data");
        let create = || EventKind::Create(CreateKind::File);

        assert!(is_relevant(
            &ev(create(), "/home/me/photos/a.jpg"),
            media,
            data
        ));
        assert!(is_relevant(
            &ev(
                EventKind::Modify(ModifyKind::Any),
                "/home/me/photos/2024/trip/clip.mp4"
            ),
            media,
            data
        ));

        // 非媒体文件
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/notes.txt"),
            media,
            data
        ));
        // 访问事件
        assert!(!is_relevant(
            &ev(
                EventKind::Access(notify::event::AccessKind::Any),
                "/home/me/photos/a.jpg"
            ),
            media,
            data
        ));
        // 数据目录（缩略图缓存写入不能自己触发自己）
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/data/thumbs/1/1.jpg"),
            media,
            data
        ));
        // 跳过目录里的媒体文件
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/node_modules/pkg/x.jpg"),
            media,
            data
        ));
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/.git/y.jpg"),
            media,
            data
        ));
        // 项目前端目录里的图片（web/dist、web/public）不触发扫描
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/web/public/favicon-32.png"),
            media,
            data
        ));
        assert!(!is_relevant(
            &ev(create(), "/home/me/photos/web/dist/apple-touch-icon.png"),
            media,
            data
        ));
        // 媒体目录之外
        assert!(!is_relevant(
            &ev(create(), "/home/me/elsewhere/a.jpg"),
            media,
            data
        ));
    }

    #[test]
    fn rename_event_returns_both_old_and_new_paths() {
        let media = Path::new("/home/me/photos");
        let data = Path::new("/home/me/photos/data");
        let event = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path("/home/me/photos/old.jpg".into())
            .add_path("/home/me/photos/new.jpg".into());
        let paths = relevant_paths(&event, media, data);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/me/photos/old.jpg"),
                PathBuf::from("/home/me/photos/new.jpg")
            ]
        );
    }

    #[test]
    fn rescan_flag_is_detected() {
        let event = notify::Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
        assert!(event.need_rescan());
    }
}
