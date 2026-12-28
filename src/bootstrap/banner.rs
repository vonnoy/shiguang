//! Rocket 风格的启动横幅：ASCII 标题 + 分组参数表。
//!
//! 输出约定：
//! - 文本日志模式：直接写 stdout；stdout 是交互式终端、未设置 `NO_COLOR` 且终端支持 ANSI 时带颜色，
//!   否则输出同一布局的纯文本（方便重定向到文件或复制）。
//! - JSON 日志模式（`SHIGUANG_LOG_FORMAT=json`）：不打印装饰文本，改为一条结构化 `tracing::info!` 事件。
//! - 开启文件日志（`SHIGUANG_LOG_FILE`）时，额外发一条简短的 `tracing::info!`，让文件日志里也留有就绪记录。
//!
//! 启动过程的零散步骤日志已降到 `debug`，`info` 级别只看这张表 + 警告/错误。

use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};
use std::path::Path;
use std::time::Duration;

use crate::config::{DeployMode, WebMode};
use crate::service::proxy::PROXY_MAX_CONCURRENCY;
use crate::service::upload::free_space_bytes;
use crate::state::AppState;

use super::logging;
use super::servers::Servers;

/// ANSI Shadow 字体的 "SHIGUANG" 大字（6 行等宽，每行 71 列）。
const LOGO: [&str; 6] = [
    "███████╗ ██╗  ██╗ ██╗  ██████╗  ██╗   ██╗  █████╗  ███╗   ██╗  ██████╗ ",
    "██╔════╝ ██║  ██║ ██║ ██╔════╝  ██║   ██║ ██╔══██╗ ████╗  ██║ ██╔════╝ ",
    "███████╗ ███████║ ██║ ██║  ███╗ ██║   ██║ ███████║ ██╔██╗ ██║ ██║  ███╗",
    "╚════██║ ██╔══██║ ██║ ██║   ██║ ██║   ██║ ██╔══██║ ██║╚██╗██║ ██║   ██║",
    "███████║ ██║  ██║ ██║ ╚██████╔╝ ╚██████╔╝ ██║  ██║ ██║ ╚████║ ╚██████╔╝",
    "╚══════╝ ╚═╝  ╚═╝ ╚═╝  ╚═════╝   ╚═════╝  ╚═╝  ╚═╝ ╚═╝  ╚═══╝  ╚═════╝ ",
];

/// 表格总可见宽度（含左右边框）。
const TABLE_WIDTH: usize = 62;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const BOLD_CYAN: &str = "\x1b[1;96m";
const BORDER: &str = "\x1b[2;36m";
const KEY: &str = "\x1b[90m";
const GOOD: &str = "\x1b[32m";
const WARN: &str = "\x1b[33m";
const DIM: &str = "\x1b[2m";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Good,
    Warn,
    Dim,
}

struct Row {
    key: &'static str,
    value: String,
    tone: Tone,
}

impl Row {
    fn new(key: &'static str, value: impl Into<String>) -> Self {
        Self {
            key,
            value: value.into(),
            tone: Tone::Normal,
        }
    }

    fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

struct Section {
    title: &'static str,
    rows: Vec<Row>,
}

/// 启动时可展示的全部运行参数（收集一次，文本横幅与 JSON 事件共用）。
struct Facts {
    version: String,
    git_sha: String,
    build_time: String,
    platform: String,
    pid: u32,
    startup: String,
    startup_ms: u128,
    cpu_cores: usize,
    tokio_workers: usize,
    deploy_mode: &'static str,
    http_url: String,
    bind_note: String,
    https: String,
    http3: String,
    trusted_proxies: String,
    admin_password: String,
    upload_password: String,
    viewer_password: String,
    rate_limit: String,
    media_dir: String,
    data_dir: String,
    database: String,
    disk_free: String,
    storage_quota: String,
    web_assets: String,
    ffmpeg: String,
    watcher: String,
    scanner: String,
    backup: String,
    db_maintenance: String,
    upload: String,
    proxy: String,
    trash: String,
    log: String,
}

impl Facts {
    fn collect(state: &AppState, servers: &Servers, watcher_ok: bool, startup: Duration) -> Self {
        let config = &state.config;
        let sha = env!("SHIGUANG_GIT_SHA").to_string();
        let version = if sha == "unknown" {
            format!("v{}", env!("CARGO_PKG_VERSION"))
        } else {
            format!("v{} ({sha})", env!("CARGO_PKG_VERSION"))
        };
        let build_time = env!("SHIGUANG_BUILD_EPOCH")
            .parse::<i64>()
            .ok()
            .filter(|&e| e > 0)
            .and_then(|e| chrono::DateTime::from_timestamp(e, 0))
            .map(|dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "未知".to_string());
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let tokio_workers = tokio::runtime::Handle::current().metrics().num_workers();

        let deploy_mode = config.deploy_mode.as_str();
        let bind_ip = config.bind_ip();
        let http_url = if bind_ip.is_unspecified() {
            format!("http://127.0.0.1:{}/", config.port)
        } else {
            format!("http://{bind_ip}:{}/", config.port)
        };
        let bind_note = if bind_ip.is_unspecified() {
            format!("绑定 {bind_ip}:{}（局域网用本机 IP 访问）", config.port)
        } else {
            format!("绑定 {bind_ip}:{}", config.port)
        };

        let https = if config.https_port == 0 {
            "未启用（SHIGUANG_HTTPS_PORT=0）".to_string()
        } else if servers.https_started {
            let source = servers.tls_source.as_deref().unwrap_or("未知");
            format!(
                "https://{}:{}/ · HTTP/1.1 + HTTP/2（证书：{source}）",
                https_host(bind_ip),
                config.https_port
            )
        } else {
            "配置了端口但启动失败，详见上方警告".to_string()
        };
        let http3 = if config.https_port == 0 || !config.http3_enabled {
            "未启用".to_string()
        } else if servers.http3_started {
            format!("已启用（UDP :{}，Alt-Svc）", config.https_port)
        } else {
            "启动失败（HTTPS 仍可用）".to_string()
        };

        let trusted_proxies = if config.trusted_proxies.is_empty() {
            "未配置".to_string()
        } else {
            format!("已配置 {} 条规则", config.trusted_proxies.len())
        };

        let intranet = config.deploy_mode == DeployMode::Intranet;
        let admin_password = match (&config.admin_password, intranet) {
            (Some(_), _) => "已设置".to_string(),
            (None, true) => "未设置（内网模式免口令）".to_string(),
            (None, false) => "未设置".to_string(),
        };
        let upload_password = if intranet {
            "未设置（内网模式免口令）".to_string()
        } else if config.upload_password.is_some() {
            "已设置".to_string()
        } else if config.admin_password.is_some() {
            "未单独设置（沿用后台口令）".to_string()
        } else {
            "未设置（开放上传）".to_string()
        };
        let viewer_password = if intranet {
            "未开启（内网模式忽略）".to_string()
        } else if config.viewer_password.is_some() {
            "已开启".to_string()
        } else {
            "未开启（浏览端公开）".to_string()
        };
        let rate_limit = if intranet {
            "已关闭（内网模式）".to_string()
        } else {
            format!(
                "上传 {} · 写入 {}",
                rate_desc(config.upload_rate_per_min),
                rate_desc(config.write_rate_per_min)
            )
        };

        let db_path = config.db_path();
        let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        let mut wal_path = db_path.clone().into_os_string();
        wal_path.push("-wal");
        let wal_bytes = std::fs::metadata(Path::new(&wal_path))
            .map(|m| m.len())
            .unwrap_or(0);
        let database = if wal_bytes > 0 {
            format!(
                "{}（{}，WAL {}）",
                db_path.display(),
                format_bytes(db_bytes),
                format_bytes(wal_bytes)
            )
        } else {
            format!("{}（{}）", db_path.display(), format_bytes(db_bytes))
        };
        let free = free_space_bytes(&config.data_dir);
        let disk_free = if free == u64::MAX {
            "未知".to_string()
        } else {
            format_bytes(free)
        };
        let storage_quota = if config.storage_quota_bytes == 0 {
            "不限".to_string()
        } else {
            format_bytes(config.storage_quota_bytes)
        };
        let web_assets = match config.web_mode {
            WebMode::Embed => "embed（内嵌二进制）".to_string(),
            WebMode::Static => format!(
                "static · {}",
                config
                    .web_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ),
        };
        let ffmpeg = config
            .ffmpeg
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "未找到（视频不会有缩略图/时长；安装后重启即可）".to_string());

        let watcher = if watcher_ok {
            "已启用".to_string()
        } else {
            "启动失败（不影响手动扫描，详见上方警告）".to_string()
        };
        let scanner = if state.services.scanner.snapshot().running {
            "后台扫描中（启动时已触发）".to_string()
        } else {
            "空闲".to_string()
        };
        let backup = if config.backup_interval_hours == 0 {
            "已关闭（SHIGUANG_BACKUP_HOURS=0）".to_string()
        } else {
            format!(
                "每 {} 小时，保留 {} 份",
                config.backup_interval_hours, config.backup_keep
            )
        };
        let upload = if config.min_free_bytes == 0 {
            format!("{} 路 · 磁盘空间不检查", config.upload_max_concurrency)
        } else {
            format!(
                "{} 路 · 至少保留 {} 空闲",
                config.upload_max_concurrency,
                format_bytes(config.min_free_bytes)
            )
        };
        let proxy = if config.proxy_max_bytes == 0 {
            format!("不清理（并发 {PROXY_MAX_CONCURRENCY}）")
        } else {
            format!(
                "上限 {}（并发 {PROXY_MAX_CONCURRENCY}）",
                format_bytes(config.proxy_max_bytes)
            )
        };
        let log = format!(
            "{} · {}",
            if logging::json_format_enabled() {
                "json"
            } else {
                "text"
            },
            match logging::log_file_path() {
                Some(path) => format!("控制台 + 文件 {}", path.display()),
                None => "仅控制台".to_string(),
            }
        );

        Self {
            version,
            git_sha: sha,
            build_time,
            platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            pid: std::process::id(),
            startup: format_duration(startup),
            startup_ms: startup.as_millis(),
            cpu_cores,
            tokio_workers,
            deploy_mode,
            http_url,
            bind_note,
            https,
            http3,
            trusted_proxies,
            admin_password,
            upload_password,
            viewer_password,
            rate_limit,
            media_dir: config.media_dir.display().to_string(),
            data_dir: config.data_dir.display().to_string(),
            database,
            disk_free,
            storage_quota,
            web_assets,
            ffmpeg,
            watcher,
            scanner,
            backup,
            db_maintenance: "每 12 小时（PRAGMA optimize + WAL checkpoint）".to_string(),
            upload,
            proxy,
            trash: format!("{} 天", config.trash_days),
            log,
        }
    }

    fn sections(&self) -> Vec<Section> {
        let intranet = self.deploy_mode == "intranet";
        let deploy_label = if intranet {
            "intranet（内网免口令）"
        } else {
            "public（对外部署）"
        };
        let https_tone = if self.https.starts_with("未启用") {
            Tone::Dim
        } else if self.https.starts_with("配置了端口") {
            Tone::Warn
        } else {
            Tone::Good
        };
        let http3_tone = if self.http3 == "未启用" {
            Tone::Dim
        } else if self.http3.starts_with("启动失败") {
            Tone::Warn
        } else {
            Tone::Good
        };
        let password_on = |value: &str| {
            if value.starts_with("已设置") || value.starts_with("已开启") {
                Tone::Good
            } else if value.starts_with("未设置（开放") || value.starts_with("未开启（浏览端公开")
            {
                Tone::Warn
            } else {
                Tone::Dim
            }
        };

        vec![
            Section {
                title: "运行环境",
                rows: vec![
                    Row::new("版本", self.version.as_str()),
                    Row::new("构建时间", self.build_time.as_str()),
                    Row::new("运行平台", self.platform.as_str()),
                    Row::new(
                        "进程",
                        format!("PID {} · 启动耗时 {}", self.pid, self.startup),
                    ),
                    Row::new("CPU 逻辑核心", self.cpu_cores.to_string()),
                    Row::new(
                        "Tokio Worker",
                        format!("{} 线程 · 阻塞线程上限 512（默认）", self.tokio_workers),
                    ),
                ],
            },
            Section {
                title: "网络与协议",
                rows: vec![
                    Row::new("部署模式", deploy_label),
                    Row::new("HTTP", format!("{}  {}", self.http_url, self.bind_note))
                        .tone(Tone::Good),
                    Row::new("HTTPS", self.https.as_str()).tone(https_tone),
                    Row::new("HTTP/3", self.http3.as_str()).tone(http3_tone),
                    Row::new("可信代理", self.trusted_proxies.as_str()).tone(
                        if self.trusted_proxies == "未配置" {
                            Tone::Dim
                        } else {
                            Tone::Normal
                        },
                    ),
                    Row::new("后台口令", self.admin_password.as_str())
                        .tone(password_on(&self.admin_password)),
                    Row::new("上传口令", self.upload_password.as_str())
                        .tone(password_on(&self.upload_password)),
                    Row::new("浏览者口令", self.viewer_password.as_str())
                        .tone(password_on(&self.viewer_password)),
                    Row::new("接口限流", self.rate_limit.as_str()).tone(if intranet {
                        Tone::Dim
                    } else {
                        Tone::Normal
                    }),
                ],
            },
            Section {
                title: "存储与外部工具",
                rows: vec![
                    Row::new("媒体目录", self.media_dir.as_str()),
                    Row::new("数据目录", self.data_dir.as_str()),
                    Row::new("数据库", self.database.as_str()),
                    Row::new("磁盘可用空间", self.disk_free.as_str()),
                    Row::new("媒体库配额", self.storage_quota.as_str()),
                    Row::new("前端资源", self.web_assets.as_str()),
                    Row::new("ffmpeg", self.ffmpeg.as_str()).tone(
                        if self.ffmpeg.starts_with("未找到") {
                            Tone::Warn
                        } else {
                            Tone::Good
                        },
                    ),
                ],
            },
            Section {
                title: "后台任务与功能",
                rows: vec![
                    Row::new("文件监听", self.watcher.as_str()).tone(
                        if self.watcher == "已启用" {
                            Tone::Good
                        } else {
                            Tone::Warn
                        },
                    ),
                    Row::new("扫描状态", self.scanner.as_str()),
                    Row::new("自动备份", self.backup.as_str()).tone(
                        if self.backup.starts_with("已关闭") {
                            Tone::Dim
                        } else {
                            Tone::Normal
                        },
                    ),
                    Row::new("数据库维护", self.db_maintenance.as_str()),
                    Row::new("上传", self.upload.as_str()),
                    Row::new("显示代理缓存", self.proxy.as_str()),
                    Row::new("回收站保留", self.trash.as_str()),
                    Row::new("日志输出", self.log.as_str()),
                ],
            },
        ]
    }
}

/// 打印启动横幅（文本模式）或输出结构化就绪日志（JSON / 文件日志模式）。
pub(super) fn print_startup_banner(
    state: &AppState,
    servers: &Servers,
    watcher_ok: bool,
    startup: Duration,
) {
    let facts = Facts::collect(state, servers, watcher_ok, startup);
    if logging::json_format_enabled() {
        tracing::info!(
            version = %facts.version,
            git_sha = %facts.git_sha,
            deploy_mode = facts.deploy_mode,
            http_url = %facts.http_url,
            https = %facts.https,
            http3 = %facts.http3,
            cpu_cores = facts.cpu_cores,
            tokio_workers = facts.tokio_workers,
            pid = facts.pid,
            media_dir = %facts.media_dir,
            data_dir = %facts.data_dir,
            watcher = %facts.watcher,
            backup = %facts.backup,
            startup_ms = facts.startup_ms,
            "拾光已就绪"
        );
        return;
    }
    if logging::log_file_path().is_some() {
        // 文本模式下横幅只写 stdout；文件日志里保留一条可检索的就绪记录
        tracing::info!(
            version = %facts.version,
            url = %facts.http_url,
            startup_ms = facts.startup_ms,
            "服务已就绪"
        );
    }
    let color = colors_enabled();
    let sections = facts.sections();
    let text = render(&sections, &facts.version, color);
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

fn render(sections: &[Section], version: &str, color: bool) -> String {
    let mut out = String::new();
    for line in LOGO {
        if color {
            let _ = writeln!(out, "{BOLD_CYAN}   {}{RESET}", line.trim_end());
        } else {
            let _ = writeln!(out, "   {}", line.trim_end());
        }
    }
    out.push('\n');
    if color {
        let _ = writeln!(
            out,
            "  {BOLD}拾光 · 家庭回忆流{RESET}  {DIM}{version}{RESET}\n"
        );
    } else {
        let _ = writeln!(out, "  拾光 · 家庭回忆流  {version}\n");
    }

    for section in sections {
        let title_width = display_width(section.title);
        let header_dashes = (TABLE_WIDTH - 6).saturating_sub(title_width).max(1);
        let border = |s: &str| {
            if color {
                format!("{BORDER}{s}{RESET}")
            } else {
                s.to_string()
            }
        };
        let title = if color {
            format!("{BOLD_CYAN}{}{RESET}", section.title)
        } else {
            section.title.to_string()
        };
        let _ = writeln!(
            out,
            "  {}{}{}{}",
            border("╭─ "),
            title,
            border(" "),
            border(&"─".repeat(header_dashes))
        );

        let max_key = section
            .rows
            .iter()
            .map(|row| display_width(row.key))
            .max()
            .unwrap_or(0);
        for row in &section.rows {
            let key_pad = max_key.saturating_sub(display_width(row.key));
            let key = if color {
                format!("{KEY}{}{RESET}", row.key)
            } else {
                row.key.to_string()
            };
            let tone_code = match row.tone {
                Tone::Normal => "",
                Tone::Good => GOOD,
                Tone::Warn => WARN,
                Tone::Dim => DIM,
            };
            let value = if color && !tone_code.is_empty() {
                format!("{tone_code}{}{RESET}", row.value)
            } else {
                row.value.clone()
            };
            let _ = writeln!(
                out,
                "  {} {key}{}  {value}",
                border("│"),
                " ".repeat(key_pad)
            );
        }
        let _ = writeln!(
            out,
            "  {}{}\n",
            border("╰"),
            border(&"─".repeat(TABLE_WIDTH - 3))
        );
    }
    out
}

fn https_host(ip: std::net::IpAddr) -> String {
    match ip {
        std::net::IpAddr::V4(v4) if v4.is_unspecified() => "127.0.0.1".to_string(),
        std::net::IpAddr::V6(v6) if v6.is_unspecified() => "127.0.0.1".to_string(),
        other => other.to_string(),
    }
}

fn rate_desc(per_min: u32) -> String {
    if per_min == 0 {
        "不限".to_string()
    } else {
        format!("{per_min} 次/分")
    }
}

fn format_duration(d: Duration) -> String {
    if d.as_secs() >= 1 {
        format!("{:.2}s", d.as_secs_f64())
    } else {
        format!("{}ms", d.as_millis())
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// 终端显示宽度：CJK 等宽字符按 2 列算，其余按 1 列（用来对齐中文标签）。
fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

fn char_width(c: char) -> usize {
    match c as u32 {
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

fn colors_enabled() -> bool {
    if std::env::var("NO_COLOR").is_ok_and(|v| !v.is_empty()) {
        return false;
    }
    if std::env::var("TERM").is_ok_and(|v| v == "dumb") {
        return false;
    }
    if !std::io::stdout().is_terminal() {
        return false;
    }
    #[cfg(windows)]
    {
        enable_windows_vt()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Windows 控制台默认不解析 ANSI 转义序列，需要先给 stdout 打开 VT 处理模式。
#[cfg(windows)]
fn enable_windows_vt() -> bool {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        fn GetConsoleMode(h_console_output: *mut c_void, lp_mode: *mut u32) -> i32;
        fn SetConsoleMode(h_console_output: *mut c_void, dw_mode: u32) -> i32;
    }

    const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() {
            return false;
        }
        let mut mode = 0u32;
        if GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        if mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0 {
            return true;
        }
        SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_sections() -> Vec<Section> {
        vec![Section {
            title: "运行环境",
            rows: vec![
                Row::new("版本", "v0.1.0 (abc123)"),
                Row::new("文件监听", "已启用").tone(Tone::Good),
            ],
        }]
    }

    #[test]
    fn display_width_counts_cjk_as_two_columns() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("运行环境"), 8);
        assert_eq!(display_width("HTTP/3"), 6);
    }

    #[test]
    fn render_plain_has_no_ansi_escape_and_contains_sections() {
        let text = render(&sample_sections(), "v0.1.0", false);
        assert!(!text.contains('\x1b'), "纯文本模式不应含 ANSI 转义");
        assert!(text.contains("SHIGUANG") || text.contains('█'));
        assert!(text.contains("运行环境"));
        assert!(text.contains("v0.1.0"));
        assert!(text.contains("文件监听"));
    }

    #[test]
    fn render_colored_uses_ansi_escape() {
        let text = render(&sample_sections(), "v0.1.0", true);
        assert!(text.contains('\x1b'));
        // 去掉 ANSI 后正文内容不变
        let plain = render(&sample_sections(), "v0.1.0", false);
        let stripped: String = strip_ansi(&text);
        assert_eq!(
            stripped.lines().collect::<Vec<_>>(),
            plain.lines().collect::<Vec<_>>()
        );
    }

    fn strip_ansi(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // 跳过 CSI 序列直到字母结尾
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn format_bytes_and_duration() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_duration(Duration::from_millis(42)), "42ms");
        assert_eq!(format_duration(Duration::from_millis(1250)), "1.25s");
    }
}
