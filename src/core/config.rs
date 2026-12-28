//! 环境变量配置。所有可调项集中在这里，其他模块只读 `Config`。
//!
//! 阅读提示：入口是 [`Config::from_env`]，它只负责「按主题分组调用解析函数」；
//! 每个 `parse_*` / `resolve_*` 函数各自负责一类配置的「读取 + 校验 + 默认值」。
//! 想查某个环境变量怎么处理的，直接搜变量名即可定位到对应分组函数。

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::client_ip::TrustedProxies;

/// 前端资源来源：embed = 编译进 exe；static = 运行时读取磁盘 web/dist 目录。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebMode {
    Embed,
    Static,
}

/// 部署模式：intranet = 仅家庭局域网，后台/上传/扫描免口令、关闭 IP 限流；
/// public = 对外部署，强制配置后台口令，所有写入口受口令与限流保护。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployMode {
    Intranet,
    Public,
}

impl DeployMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "intranet" | "lan" | "local" | "private" => Some(DeployMode::Intranet),
            "public" | "internet" | "external" | "wan" => Some(DeployMode::Public),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DeployMode::Intranet => "intranet",
            DeployMode::Public => "public",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    /// 部署模式（SHIGUANG_DEPLOY_MODE=intranet|public，默认 public）。
    pub deploy_mode: DeployMode,
    /// 监听地址（SHIGUANG_BIND）。None 时按模式取默认：public → 127.0.0.1，intranet → 0.0.0.0。
    pub bind_ip: Option<IpAddr>,
    /// 可信反向代理 IP / CIDR（SHIGUANG_TRUST_PROXY）；只有来自这些地址的请求才采信 X-Forwarded-*。
    pub trusted_proxies: TrustedProxies,
    /// 媒体目录（扫描范围）。默认是进程当前目录，可用 SHIGUANG_MEDIA_DIR 覆盖。
    pub media_dir: PathBuf,
    /// 数据目录：shiguang.db + thumbs/。默认 ./data。
    pub data_dir: PathBuf,
    pub port: u16,
    /// 整理者后台口令；为空表示后台功能关闭（起用）。
    pub admin_password: Option<String>,
    /// 上传口令；未设置时回退后台口令，两者都为空则上传保持开放（兼容旧部署）。
    pub upload_password: Option<String>,
    /// 浏览者访问口令（SHIGUANG_VIEWER_PASSWORD，可选）。设置后 public 模式浏览端（时间轴/详情/媒体/互动）需要先输入口令；内网模式忽略。
    pub viewer_password: Option<String>,
    /// 同时处理的上传请求数上限（SHIGUANG_UPLOAD_CONCURRENCY，默认 4）
    pub upload_max_concurrency: usize,
    /// 上传/转码前要求磁盘至少保留的空闲空间（字节，SHIGUANG_MIN_FREE_MB，默认 512，0=不检查）
    pub min_free_bytes: u64,
    /// 代理缓存上限（字节，SHIGUANG_PROXY_MAX_GB，默认 20，0=不清理）
    pub proxy_max_bytes: u64,
    /// 自动备份间隔小时（SHIGUANG_BACKUP_HOURS，默认 24，0=关闭自动备份）
    pub backup_interval_hours: u64,
    /// 自动备份保留份数（SHIGUANG_BACKUP_KEEP，默认 7，至少 1）
    pub backup_keep: usize,
    /// 媒体库总容量配额（字节，SHIGUANG_STORAGE_QUOTA_GB，默认 0=不限）
    pub storage_quota_bytes: u64,
    /// 单 IP 上传接口每分钟请求上限（SHIGUANG_UPLOAD_RATE_PER_MIN，默认 300，0=不限）
    pub upload_rate_per_min: u32,
    /// 单 IP 浏览者写接口（隐藏/评论/回应/片单）每分钟请求上限（SHIGUANG_WRITE_RATE_PER_MIN，默认 60，0=不限）
    pub write_rate_per_min: u32,
    /// 显示代理生成失败后的冷却秒数（SHIGUANG_PROXY_FAIL_COOLDOWN_SECS，默认 300，0=不冷却）
    pub proxy_fail_cooldown_secs: u64,
    /// 单步耗时达到该毫秒数以 warn 记录「慢步骤」（SHIGUANG_SLOW_STEP_MS，默认 100，0=只记 debug）
    pub slow_step_ms: u64,
    /// API 请求总耗时达到该毫秒数以 warn 记录「慢请求」（SHIGUANG_SLOW_REQUEST_MS，默认 500，0=不告警）
    pub slow_request_ms: u64,
    /// 前端独立部署时允许的跨域 Origin；为空 = 同源，不启用 CORS。
    pub cors_allow_origin: Option<String>,
    /// 前端资源模式：embed（默认）或 static。
    pub web_mode: WebMode,
    /// static 模式下的前端产物目录（默认 ./web/dist）。
    pub web_dir: Option<PathBuf>,
    /// HTTPS 端口（TCP：HTTP/1.1 + HTTP/2；同时可开 UDP HTTP/3）；0 = 关闭 HTTPS/HTTP3。
    pub https_port: u16,
    /// 是否在同一端口上启用 HTTP/3（UDP/QUIC）。
    pub http3_enabled: bool,
    /// 用户提供的 TLS 证书/私钥（PEM）；未设置时自动生成并持久化自签证书到 data/tls/。
    pub tls_cert: Option<PathBuf>,
    pub tls_key: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    /// 回收站保留天数（SHIGUANG_TRASH_DAYS，默认 30，至少 1）
    pub trash_days: i64,
}

impl Config {
    /// 读取环境变量（含 `.env`）并校验，得到全局不可变配置。
    ///
    /// 这里只做编排：按主题分组调用私有解析函数。这样每个变量「怎么解析、默认值是什么、
    /// 非法时怎么报错」都集中在对应的小函数里，改一类配置不用通读 200 多行。
    ///
    /// 调用顺序有讲究：先确定 `cwd`（相对路径的解析基准），再解析目录；
    /// 口令校验依赖部署模式，所以部署模式必须先解析出来。
    pub fn from_env() -> Result<Self> {
        let _ = dotenvy::dotenv(); // 没有 .env 文件也没关系
        let cwd = resolve_cwd()?;

        // 目录类：后续相对路径都以 cwd 为基准
        let media_dir = resolve_media_dir(&cwd)?;
        let data_dir = resolve_data_dir(&cwd)?;

        // 端口 → 部署模式 → 口令（口令长度校验依赖部署模式）
        let port = parse_port()?;
        let deploy_mode = parse_deploy_mode()?;
        let passwords = parse_passwords(deploy_mode)?;

        // 网络与跨域
        let bind_ip = parse_bind_ip()?;
        let trusted_proxies = parse_trusted_proxies()?;
        let cors_allow_origin = env_nonempty("SHIGUANG_CORS_ALLOW_ORIGIN");

        // 限流 / 配额 / 运维阈值（部分在 intranet 模式下被强制关闭）
        let limits = parse_limits(deploy_mode)?;

        // 前端静态资源来源（embed 内嵌 / static 读取磁盘）
        let (web_mode, web_dir) = parse_web_settings(&cwd)?;

        // HTTPS / HTTP3 与 TLS 证书
        let https = parse_https_settings(&cwd)?;

        // 外部媒体工具（ffmpeg / ffprobe）
        let (ffmpeg, ffprobe) = find_tools(&cwd);

        Ok(Self {
            deploy_mode,
            bind_ip,
            trusted_proxies,
            media_dir,
            data_dir,
            port,
            admin_password: passwords.admin,
            upload_password: passwords.upload,
            viewer_password: passwords.viewer,
            upload_max_concurrency: limits.upload_max_concurrency,
            min_free_bytes: limits.min_free_bytes,
            proxy_max_bytes: limits.proxy_max_bytes,
            backup_interval_hours: limits.backup_interval_hours,
            backup_keep: limits.backup_keep,
            storage_quota_bytes: limits.storage_quota_bytes,
            upload_rate_per_min: limits.upload_rate_per_min,
            write_rate_per_min: limits.write_rate_per_min,
            proxy_fail_cooldown_secs: limits.proxy_fail_cooldown_secs,
            slow_step_ms: limits.slow_step_ms,
            slow_request_ms: limits.slow_request_ms,
            cors_allow_origin,
            web_mode,
            web_dir,
            https_port: https.port,
            http3_enabled: https.http3_enabled,
            tls_cert: https.tls_cert,
            tls_key: https.tls_key,
            ffmpeg,
            ffprobe,
            trash_days: limits.trash_days,
        })
    }

    /// 实际监听 IP：显式 SHIGUANG_BIND 优先；否则 public 默认只监听本机（配合反向代理），
    /// intranet 默认 0.0.0.0 方便局域网设备访问。
    pub fn bind_ip(&self) -> IpAddr {
        self.bind_ip.unwrap_or(match self.deploy_mode {
            DeployMode::Public => IpAddr::V4(Ipv4Addr::LOCALHOST),
            DeployMode::Intranet => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        })
    }

    pub fn bind_addr(&self) -> SocketAddr {
        SocketAddr::new(self.bind_ip(), self.port)
    }

    pub fn https_bind_addr(&self) -> SocketAddr {
        SocketAddr::new(self.bind_ip(), self.https_port)
    }

    /// 测试用默认配置（避免每个测试字面量重复维护全部字段）。
    #[doc(hidden)]
    pub fn for_test(media_dir: PathBuf, data_dir: PathBuf, web_dir: Option<PathBuf>) -> Self {
        let web_mode = if web_dir.is_some() {
            WebMode::Static
        } else {
            WebMode::Embed
        };
        Self {
            deploy_mode: DeployMode::Public,
            bind_ip: None,
            trusted_proxies: TrustedProxies::default(),
            media_dir,
            data_dir,
            port: 0,
            admin_password: None,
            upload_password: None,
            viewer_password: None,
            upload_max_concurrency: 4,
            min_free_bytes: 0,
            proxy_max_bytes: 0,
            backup_interval_hours: 0,
            backup_keep: 7,
            storage_quota_bytes: 0,
            upload_rate_per_min: 0,
            write_rate_per_min: 0,
            proxy_fail_cooldown_secs: 0,
            slow_step_ms: 100,
            slow_request_ms: 500,
            cors_allow_origin: None,
            web_mode,
            web_dir,
            https_port: 0,
            http3_enabled: false,
            tls_cert: None,
            tls_key: None,
            ffmpeg: None,
            ffprobe: None,
            trash_days: 30,
        }
    }

    /// 测试用：在默认测试配置基础上对个别字段做覆盖（避免各测试文件手写整份 Config 字面量）。
    #[doc(hidden)]
    pub fn for_test_with(
        media_dir: PathBuf,
        data_dir: PathBuf,
        web_dir: Option<PathBuf>,
        patch: impl FnOnce(&mut Self),
    ) -> Self {
        let mut config = Self::for_test(media_dir, data_dir, web_dir);
        patch(&mut config);
        config
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("shiguang.db")
    }

    pub fn thumbs_dir(&self) -> PathBuf {
        self.data_dir.join("thumbs")
    }

    pub fn proxies_dir(&self) -> PathBuf {
        self.data_dir.join("proxies")
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.data_dir.join("trash")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }
}

// ---------------------------------------------------------------------------
// 分组解析函数（由 Config::from_env 调用）
// ---------------------------------------------------------------------------

/// 口令三元组：后台 / 上传 / 浏览者。各自为 `None` 时的语义见 `Config` 字段注释。
struct Passwords {
    admin: Option<String>,
    upload: Option<String>,
    viewer: Option<String>,
}

/// 限流、配额与运维阈值。字段含义与环境变量见 `Config` 对应字段的文档注释。
struct Limits {
    upload_max_concurrency: usize,
    min_free_bytes: u64,
    proxy_max_bytes: u64,
    backup_interval_hours: u64,
    backup_keep: usize,
    storage_quota_bytes: u64,
    upload_rate_per_min: u32,
    write_rate_per_min: u32,
    proxy_fail_cooldown_secs: u64,
    slow_step_ms: u64,
    slow_request_ms: u64,
    trash_days: i64,
}

/// HTTPS / HTTP3 / TLS 证书相关配置。
struct HttpsSettings {
    port: u16,
    http3_enabled: bool,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
}

/// 确定「相对路径解析基准目录」`cwd`。
///
/// 已经由 `dotenvy::dotenv()` 读过当前目录的 `.env`。特例：如果当前目录是 `web/` 前端源码目录
/// （通过 `vite.config.ts` + `package.json` 里的 `shiguang-web` 识别），且用户没有显式指定
/// 媒体/数据目录，就自动退回上级项目目录并补读上级 `.env`。
///
/// 原因：终端停在 `web/` 时执行 `../shiguang.exe`，会把 `data/`、`uploads/` 建在前端源码里，
/// 还可能把 `web/dist` 的图标和测试素材扫进媒体库。
fn resolve_cwd() -> Result<PathBuf> {
    let mut cwd = std::env::current_dir().context("获取当前目录失败")?;
    if env_nonempty("SHIGUANG_MEDIA_DIR").is_none()
        && env_nonempty("SHIGUANG_DATA_DIR").is_none()
        && looks_like_frontend_dir(&cwd)
        && let Some(parent) = cwd.parent()
    {
        let parent = parent.to_path_buf();
        let _ = dotenvy::from_path(parent.join(".env"));
        tracing::warn!(
            from = %cwd.display(),
            to = %parent.display(),
            "检测到在 web 前端目录启动，已自动改用上级目录作为媒体/数据目录（建议在项目根运行 shiguang.exe）"
        );
        cwd = parent;
    }
    Ok(cwd)
}

/// 媒体目录（SHIGUANG_MEDIA_DIR）：默认就是 cwd；必须已存在；
/// 规范化为绝对路径，因为扫描去重、路径比较都依赖这个字符串稳定一致。
fn resolve_media_dir(cwd: &Path) -> Result<PathBuf> {
    let media_dir = match env_nonempty("SHIGUANG_MEDIA_DIR") {
        Some(v) => resolve_against(cwd, &v),
        None => cwd.to_path_buf(),
    };
    if !media_dir.is_dir() {
        bail!(
            "SHIGUANG_MEDIA_DIR 指向的目录不存在：{}",
            media_dir.display()
        );
    }
    std::fs::canonicalize(&media_dir).context("规范化媒体目录失败")
}

/// 数据目录（SHIGUANG_DATA_DIR）：默认 cwd/data；顺手建好 `thumbs/` 子目录，
/// 这样后续缩略图写入不需要到处 `create_dir_all`。
fn resolve_data_dir(cwd: &Path) -> Result<PathBuf> {
    let data_dir = match env_nonempty("SHIGUANG_DATA_DIR") {
        Some(v) => resolve_against(cwd, &v),
        None => cwd.join("data"),
    };
    std::fs::create_dir_all(data_dir.join("thumbs"))
        .with_context(|| format!("创建数据目录失败：{}", data_dir.display()))?;
    std::fs::canonicalize(&data_dir).context("规范化数据目录失败")
}

/// HTTP 监听端口（SHIGUANG_PORT，默认 8787）。
fn parse_port() -> Result<u16> {
    match env_nonempty("SHIGUANG_PORT") {
        Some(v) => v
            .parse::<u16>()
            .with_context(|| format!("SHIGUANG_PORT 不是合法端口：{v}")),
        None => Ok(8787),
    }
}

/// 部署模式（SHIGUANG_DEPLOY_MODE，默认 public）。
/// 默认选更安全的 public：强制要求口令；家庭内网想免口令必须显式设置。
fn parse_deploy_mode() -> Result<DeployMode> {
    match env_nonempty("SHIGUANG_DEPLOY_MODE") {
        Some(v) => DeployMode::parse(&v).ok_or_else(|| {
            anyhow::anyhow!("SHIGUANG_DEPLOY_MODE 只能是 intranet 或 public，收到：{v}")
        }),
        None => Ok(DeployMode::Public),
    }
}

/// 三类口令及其约束：
/// - 口令原样读取（不 trim），避免带首尾空格的密码被悄悄改动；
/// - 上传口令未设置时回退后台口令（兼容旧部署：只配了后台口令就能上传）；
/// - 内网模式忽略访客口令（浏览端本来就免权限）；
/// - public 模式强制后台口令 ≥ 8 字符，访客口令若设置也必须 ≥ 8 字符。
fn parse_passwords(deploy_mode: DeployMode) -> Result<Passwords> {
    let admin = env_raw("SHIGUANG_ADMIN_PASSWORD");
    let upload = env_raw("SHIGUANG_UPLOAD_PASSWORD").or_else(|| admin.clone());
    let viewer = if deploy_mode == DeployMode::Public {
        env_raw("SHIGUANG_VIEWER_PASSWORD")
    } else {
        None
    };

    if deploy_mode == DeployMode::Public {
        let admin_len = admin.as_deref().map(|p| p.chars().count()).unwrap_or(0);
        if admin_len < 8 {
            bail!(
                "对外部署（SHIGUANG_DEPLOY_MODE=public）需要设置至少 8 位的 SHIGUANG_ADMIN_PASSWORD；\
                 如果只在家庭局域网使用、不需要口令，请在 .env 里设置 SHIGUANG_DEPLOY_MODE=intranet"
            );
        }
        if let Some(viewer) = viewer.as_deref()
            && viewer.chars().count() < 8
        {
            bail!("SHIGUANG_VIEWER_PASSWORD 至少需要 8 位字符");
        }
    }

    Ok(Passwords {
        admin,
        upload,
        viewer,
    })
}

/// 显式监听地址（SHIGUANG_BIND）；支持 `localhost` 别名。未设置时由 `Config::bind_ip()` 按模式取默认。
fn parse_bind_ip() -> Result<Option<IpAddr>> {
    match env_nonempty("SHIGUANG_BIND") {
        Some(v) => {
            let lower = v.to_ascii_lowercase();
            let ip = if lower == "localhost" {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            } else {
                v.parse::<IpAddr>()
                    .with_context(|| format!("SHIGUANG_BIND 不是合法 IP 地址：{v}"))?
            };
            Ok(Some(ip))
        }
        None => Ok(None),
    }
}

/// 可信反向代理（SHIGUANG_TRUST_PROXY，逗号分隔的 IP / CIDR）。
/// 只有来自这些地址的请求才采信 X-Forwarded-*，防止客户端伪造真实 IP 绕过限流。
fn parse_trusted_proxies() -> Result<TrustedProxies> {
    match env_nonempty("SHIGUANG_TRUST_PROXY") {
        Some(v) => TrustedProxies::parse(&v),
        None => Ok(TrustedProxies::default()),
    }
}

/// 限流、配额与运维阈值。注意 intranet 模式下两个限流值强制为 0（不限流）：
/// 家庭多人同时上传 / 互动不该因为按 IP 计数被误伤。
fn parse_limits(deploy_mode: DeployMode) -> Result<Limits> {
    let upload_max_concurrency =
        env_parse_u64("SHIGUANG_UPLOAD_CONCURRENCY", 4)?.clamp(1, 32) as usize;
    let min_free_bytes = env_parse_u64("SHIGUANG_MIN_FREE_MB", 512)?.saturating_mul(1024 * 1024);
    let proxy_max_bytes =
        env_parse_u64("SHIGUANG_PROXY_MAX_GB", 20)?.saturating_mul(1024 * 1024 * 1024);
    let backup_interval_hours = env_parse_u64("SHIGUANG_BACKUP_HOURS", 24)?;
    let backup_keep = env_parse_u64("SHIGUANG_BACKUP_KEEP", 7)?.max(1) as usize;
    let storage_quota_bytes =
        env_parse_u64("SHIGUANG_STORAGE_QUOTA_GB", 0)?.saturating_mul(1024 * 1024 * 1024);
    let (upload_rate_per_min, write_rate_per_min) = if deploy_mode == DeployMode::Intranet {
        (0, 0)
    } else {
        (
            env_parse_u64("SHIGUANG_UPLOAD_RATE_PER_MIN", 300)?.min(u32::MAX as u64) as u32,
            env_parse_u64("SHIGUANG_WRITE_RATE_PER_MIN", 60)?.min(u32::MAX as u64) as u32,
        )
    };
    let proxy_fail_cooldown_secs = env_parse_u64("SHIGUANG_PROXY_FAIL_COOLDOWN_SECS", 300)?;
    let slow_step_ms = env_parse_u64("SHIGUANG_SLOW_STEP_MS", 100)?;
    let slow_request_ms = env_parse_u64("SHIGUANG_SLOW_REQUEST_MS", 500)?;
    let trash_days = match env_nonempty("SHIGUANG_TRASH_DAYS") {
        Some(v) => v
            .parse::<i64>()
            .with_context(|| format!("SHIGUANG_TRASH_DAYS 不是合法整数：{v}"))?
            .max(1),
        None => 30,
    };

    Ok(Limits {
        upload_max_concurrency,
        min_free_bytes,
        proxy_max_bytes,
        backup_interval_hours,
        backup_keep,
        storage_quota_bytes,
        upload_rate_per_min,
        write_rate_per_min,
        proxy_fail_cooldown_secs,
        slow_step_ms,
        slow_request_ms,
        trash_days,
    })
}

/// 前端静态资源来源：
/// - `SHIGUANG_WEB_MODE=embed`（默认）：构建时用 rust-embed 把 `web/dist` 编进 exe；
/// - `SHIGUANG_WEB_MODE=static`（或只设置了 `SHIGUANG_WEB_DIR` 时自动推断）：运行时读磁盘目录，
///   改完前端重新 `npm run build` 刷新浏览器即可生效，不用重编 Rust。
fn parse_web_settings(cwd: &Path) -> Result<(WebMode, Option<PathBuf>)> {
    let web_dir_env = env_nonempty("SHIGUANG_WEB_DIR");
    let web_mode = match env_nonempty("SHIGUANG_WEB_MODE")
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("embed") => WebMode::Embed,
        Some("static") | Some("dir") => WebMode::Static,
        Some(other) => {
            bail!("SHIGUANG_WEB_MODE 只能是 embed 或 static，收到：{other}");
        }
        None if web_dir_env.is_some() => WebMode::Static,
        None => WebMode::Embed,
    };
    let web_dir = match web_mode {
        WebMode::Embed => None,
        WebMode::Static => {
            let dir = match &web_dir_env {
                Some(v) => resolve_against(cwd, v),
                None => cwd.join("web").join("dist"),
            };
            if !dir.is_dir() {
                bail!(
                    "静态前端目录不存在：{}（请先 cd web && npm run build，或设置 SHIGUANG_WEB_DIR）",
                    dir.display()
                );
            }
            Some(std::fs::canonicalize(&dir).context("规范化前端目录失败")?)
        }
    };
    Ok((web_mode, web_dir))
}

/// HTTPS 端口（SHIGUANG_HTTPS_PORT，默认 8443；off/false/no 或 0 关闭）、
/// HTTP/3 开关（SHIGUANG_HTTP3，默认开）以及可选的用户 TLS 证书路径（PEM）。
fn parse_https_settings(cwd: &Path) -> Result<HttpsSettings> {
    let port = match env_nonempty("SHIGUANG_HTTPS_PORT") {
        Some(v) => {
            let lower = v.to_ascii_lowercase();
            if matches!(lower.as_str(), "off" | "false" | "no") {
                0
            } else {
                v.parse::<u16>()
                    .with_context(|| format!("SHIGUANG_HTTPS_PORT 不是合法端口：{v}"))?
            }
        }
        None => 8443,
    };
    let http3_enabled = match env_nonempty("SHIGUANG_HTTP3")
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("0" | "off" | "false" | "no") => false,
        Some("1" | "on" | "true" | "yes") | None => true,
        Some(other) => bail!("SHIGUANG_HTTP3 只能是 on/off，收到：{other}"),
    };
    let tls_cert = env_nonempty("SHIGUANG_TLS_CERT").map(|v| resolve_against(cwd, &v));
    let tls_key = env_nonempty("SHIGUANG_TLS_KEY").map(|v| resolve_against(cwd, &v));

    Ok(HttpsSettings {
        port,
        http3_enabled,
        tls_cert,
        tls_key,
    })
}

/// 查找 ffmpeg / ffprobe：显式环境变量优先，其次 cwd 与 exe 附近，最后 PATH。
/// 找不到不报错（`None`），由用到它们的服务在调用时给出可读的失败原因。
fn find_tools(cwd: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let ffmpeg = find_tool(
        "ffmpeg",
        env_nonempty("SHIGUANG_FFMPEG"),
        cwd,
        exe_dir.as_deref(),
    );
    let ffprobe = find_tool(
        "ffprobe",
        env_nonempty("SHIGUANG_FFPROBE"),
        cwd,
        exe_dir.as_deref(),
    );
    (ffmpeg, ffprobe)
}

// ---------------------------------------------------------------------------
// 通用小工具
// ---------------------------------------------------------------------------

fn env_parse_u64(name: &str, default: u64) -> Result<u64> {
    match env_nonempty(name) {
        Some(v) => v
            .parse::<u64>()
            .with_context(|| format!("{name} 不是合法非负整数：{v}")),
        None => Ok(default),
    }
}

/// 读取环境变量原值（不 trim，保留口令里的首尾空格）；空字符串视为未设置。
fn env_raw(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

/// 读取环境变量并去掉首尾空白；空字符串视为未设置（用于数值 / 路径 / 模式类配置）。
fn env_nonempty(name: &str) -> Option<String> {
    env_raw(name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 当前目录看起来是不是拾光自己的前端源码目录（web/package.json name=shiguang-web + vite.config.ts）。
fn looks_like_frontend_dir(dir: &Path) -> bool {
    if !dir.join("vite.config.ts").is_file() {
        return false;
    }
    std::fs::read_to_string(dir.join("package.json"))
        .map(|s| s.contains("\"shiguang-web\""))
        .unwrap_or(false)
}

/// 相对路径按 `base` 解析；绝对路径保持不变。
fn resolve_against(base: &Path, value: &str) -> PathBuf {
    let p = PathBuf::from(value);
    if p.is_absolute() { p } else { base.join(p) }
}

/// 按顺序找可执行文件：显式环境变量 → 当前目录 tools/ffmpeg/ → exe 旁边 tools/ffmpeg/ → PATH。
/// PATH 里的候选会真正执行一次 `-version` 确认能跑，而不是只看文件在不在。
fn find_tool(
    name: &str,
    explicit: Option<String>,
    cwd: &Path,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    let file_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };

    if let Some(v) = explicit {
        let p = resolve_against(cwd, &v);
        if p.is_file() {
            return Some(p);
        }
        tracing::warn!("配置的 {name} 路径不存在：{}，改为自动查找", p.display());
    }

    let mut candidates = vec![cwd.join("tools").join("ffmpeg").join(&file_name)];
    if let Some(dir) = exe_dir {
        // exe 所在目录及往上最多 4 级（如 target/release → 项目根）都找 tools/ffmpeg 和 tools/ffmpeg/bin
        let mut cur = Some(dir);
        for _ in 0..4 {
            let Some(d) = cur else { break };
            let base = d.join("tools").join("ffmpeg");
            candidates.push(base.join(&file_name));
            candidates.push(base.join("bin").join(&file_name));
            cur = d.parent();
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    match Command::new(name).arg("-version").output() {
        Ok(out) if out.status.success() => Some(PathBuf::from(name)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deploy_mode_parses_aliases_and_rejects_unknown() {
        assert_eq!(DeployMode::parse("intranet"), Some(DeployMode::Intranet));
        assert_eq!(DeployMode::parse(" LAN "), Some(DeployMode::Intranet));
        assert_eq!(DeployMode::parse("local"), Some(DeployMode::Intranet));
        assert_eq!(DeployMode::parse("public"), Some(DeployMode::Public));
        assert_eq!(DeployMode::parse("External"), Some(DeployMode::Public));
        assert_eq!(DeployMode::parse("cloud"), None);
    }
}
