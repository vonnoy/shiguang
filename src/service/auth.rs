//! 操作口令认证：后台与上传各自使用独立会话（HttpOnly Cookie），兼容旧请求头口令。

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::HeaderMap;

use crate::config::DeployMode;
use crate::error::AppError;

pub const COOKIE_ADMIN: &str = "sg_admin_session";
pub const COOKIE_UPLOAD: &str = "sg_upload_session";
pub const COOKIE_VIEWER: &str = "sg_viewer_session";

const SESSION_TTL_SECS: i64 = 12 * 3600;
const MAX_LOGIN_FAILS: u32 = 5;
const LOCK_SECS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Admin,
    Upload,
    Viewer,
}

impl Role {
    pub fn cookie_name(self) -> &'static str {
        match self {
            Role::Admin => COOKIE_ADMIN,
            Role::Upload => COOKIE_UPLOAD,
            Role::Viewer => COOKIE_VIEWER,
        }
    }

    fn legacy_header(self) -> &'static str {
        match self {
            Role::Admin => "x-admin-password",
            Role::Upload => "x-upload-password",
            Role::Viewer => "x-viewer-password",
        }
    }
}

#[derive(Clone)]
struct Session {
    role: Role,
    expires_at: i64,
}

#[derive(Default)]
struct FailState {
    count: u32,
    locked_until: i64,
    last_at: i64,
}

/// 恒定时间字节比较：不因为前缀匹配长度不同而提前返回。
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 提取 Cookie 头里指定名称的值。
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(axum::http::header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            if let Some((k, v)) = part.trim().split_once('=')
                && k.trim() == name
            {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// 构造登录 Cookie；HTTPS 请求自动加 Secure。
pub fn session_cookie(role: Role, token: &str, secure: bool) -> String {
    let mut s = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}",
        role.cookie_name()
    );
    if secure {
        s.push_str("; Secure");
    }
    s
}

/// 构造清除 Cookie 的响应头。
pub fn clear_cookie(role: Role, secure: bool) -> String {
    let mut s = format!(
        "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
        role.cookie_name()
    );
    if secure {
        s.push_str("; Secure");
    }
    s
}

/// 认证服务：校验口令、签发/验证短期会话、限制口令爆破。
pub struct AuthService {
    deploy_mode: DeployMode,
    admin_password: Option<String>,
    upload_password: Option<String>,
    viewer_password: Option<String>,
    sessions: Mutex<HashMap<String, Session>>,
    /// 失败计数按 (角色, 对端 IP) 隔离：一台设备试错不会把其他人一起锁住
    fails: Mutex<HashMap<(Role, Option<IpAddr>), FailState>>,
    last_sweep: AtomicI64,
}

impl AuthService {
    pub fn new(
        deploy_mode: DeployMode,
        admin_password: Option<String>,
        upload_password: Option<String>,
        viewer_password: Option<String>,
    ) -> Self {
        let upload_password = upload_password.or_else(|| admin_password.clone());
        Self {
            deploy_mode,
            admin_password,
            upload_password,
            viewer_password,
            sessions: Mutex::new(HashMap::new()),
            fails: Mutex::new(HashMap::new()),
            last_sweep: AtomicI64::new(0),
        }
    }

    /// 内网部署：后台、上传、扫描全部免口令，不校验会话。
    pub fn is_intranet(&self) -> bool {
        self.deploy_mode == DeployMode::Intranet
    }

    /// 清理过期会话（最多每 5 分钟顺手清一次，避免内存里长期保留过期 token）。
    fn sweep_sessions(&self, sessions: &mut HashMap<String, Session>, now: i64) {
        let last = self.last_sweep.load(Ordering::Relaxed);
        if now - last < 300 {
            return;
        }
        self.last_sweep.store(now, Ordering::Relaxed);
        sessions.retain(|_, s| s.expires_at > now);
    }

    pub fn admin_enabled(&self) -> bool {
        self.is_intranet() || self.admin_password.is_some()
    }

    /// 上传是否需要口令；内网部署免口令；对外部署未配置上传口令且未配置后台口令时保持开放。
    pub fn upload_required(&self) -> bool {
        !self.is_intranet() && self.upload_password.is_some()
    }

    /// 浏览端是否需要访问口令：仅对外部署且配置了 SHIGUANG_VIEWER_PASSWORD 时开启。
    pub fn viewer_required(&self) -> bool {
        !self.is_intranet() && self.viewer_password.is_some()
    }

    fn password(&self, role: Role) -> Option<&str> {
        match role {
            Role::Admin => self.admin_password.as_deref(),
            Role::Upload => self.upload_password.as_deref(),
            Role::Viewer => self.viewer_password.as_deref(),
        }
    }

    /// 用口令登录（不区分来源 IP，保留给内部调用/测试），成功返回会话 token。
    pub fn login(&self, role: Role, provided: &str) -> Result<String, AppError> {
        self.login_from(role, provided, None)
    }

    /// 用口令登录；失败计数按 (角色, 对端 IP) 隔离，连续 5 次失败锁定该 IP 60 秒。
    pub fn login_from(
        &self,
        role: Role,
        provided: &str,
        ip: Option<IpAddr>,
    ) -> Result<String, AppError> {
        if self.is_intranet() || (role == Role::Viewer && !self.viewer_required()) {
            let token = format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            tracing::info!(?role, "内网部署免口令登录");
            return Ok(token);
        }
        let Some(expected) = self.password(role) else {
            return Err(AppError::NotFound);
        };
        let now = now_secs();
        let key = (role, ip);
        {
            let mut fails = self.fails.lock().unwrap_or_else(|e| e.into_inner());
            if fails.len() > 10_000 {
                fails.retain(|_, st| st.locked_until > now || now - st.last_at <= LOCK_SECS);
                if fails.len() > 10_000 {
                    fails.clear();
                }
            }
            if let Some(st) = fails.get(&key)
                && st.locked_until > now
            {
                return Err(AppError::TooManyRequests(
                    "口令错误次数过多，请稍后再试".to_string(),
                ));
            }
            if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
                let st = fails.entry(key).or_default();
                if now - st.last_at > LOCK_SECS {
                    st.count = 0;
                }
                st.count += 1;
                st.last_at = now;
                if st.count >= MAX_LOGIN_FAILS {
                    st.count = 0;
                    st.locked_until = now + LOCK_SECS;
                }
                return Err(AppError::Unauthorized("口令不正确".to_string()));
            }
            fails.remove(&key);
        }
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        self.sweep_sessions(&mut sessions, now);
        sessions.insert(
            token.clone(),
            Session {
                role,
                expires_at: now + SESSION_TTL_SECS,
            },
        );
        tracing::info!(?role, "口令验证通过，已签发会话");
        Ok(token)
    }

    pub fn logout(&self, role: Role, headers: &HeaderMap) {
        if let Some(token) = cookie_value(headers, role.cookie_name()) {
            let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(s) = sessions.remove(&token)
                && s.role == role
            {
                tracing::info!(?role, "会话已注销");
            }
        }
    }

    fn token_valid(&self, role: Role, token: &str) -> bool {
        let now = now_secs();
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        self.sweep_sessions(&mut sessions, now);
        match sessions.get(token) {
            Some(s) if s.role == role && s.expires_at > now => true,
            Some(_) => {
                sessions.remove(token);
                false
            }
            None => false,
        }
    }

    /// 检查请求是否已认证（Cookie 会话或旧式口令请求头）；内网部署对后台直接放行。
    pub fn is_authenticated(&self, role: Role, headers: &HeaderMap) -> bool {
        if self.is_intranet() && role == Role::Admin {
            return true;
        }
        if role == Role::Viewer && !self.viewer_required() {
            return true;
        }
        self.has_explicit_credentials(role, headers)
    }

    /// 是否携带了显式的管理员凭据（Cookie 会话或口令头），不含内网免密。
    /// 用于"隐藏媒体"按设备过滤：内网免密不能让所有匿名请求都变成后台预览。
    pub fn has_explicit_credentials(&self, role: Role, headers: &HeaderMap) -> bool {
        if let Some(token) = cookie_value(headers, role.cookie_name())
            && self.token_valid(role, &token)
        {
            return true;
        }
        let Some(expected) = self.password(role) else {
            return false;
        };
        let provided = headers
            .get(role.legacy_header())
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        !provided.is_empty() && constant_time_eq(provided.as_bytes(), expected.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers_with(name: &'static str, value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(name, HeaderValue::from_str(value).unwrap());
        h
    }

    #[test]
    fn cookie_and_header_auth_work() {
        let auth = AuthService::new(
            DeployMode::Public,
            Some("admin".into()),
            Some("upload".into()),
            None,
        );
        assert!(!auth.is_authenticated(Role::Admin, &HeaderMap::new()));
        assert!(auth.is_authenticated(Role::Admin, &headers_with("x-admin-password", "admin")));
        assert!(!auth.is_authenticated(Role::Admin, &headers_with("x-upload-password", "upload")));
        let token = auth.login(Role::Upload, "upload").unwrap();
        let cookie = headers_with("cookie", &format!("foo=1; {COOKIE_UPLOAD}={token}"));
        assert!(auth.is_authenticated(Role::Upload, &cookie));
        assert!(!auth.is_authenticated(Role::Admin, &cookie));
        auth.logout(Role::Upload, &cookie);
        assert!(!auth.is_authenticated(Role::Upload, &cookie));
    }

    #[test]
    fn login_lockout_after_repeated_failures() {
        let auth = AuthService::new(DeployMode::Public, Some("pw".into()), None, None);
        for _ in 0..MAX_LOGIN_FAILS {
            assert!(matches!(
                auth.login(Role::Admin, "bad"),
                Err(AppError::Unauthorized(_))
            ));
        }
        assert!(matches!(
            auth.login(Role::Admin, "pw"),
            Err(AppError::TooManyRequests(_))
        ));
    }

    #[test]
    fn upload_falls_back_to_admin_password() {
        let auth = AuthService::new(DeployMode::Public, Some("pw".into()), None, None);
        assert!(auth.upload_required());
        assert!(auth.is_authenticated(Role::Upload, &headers_with("x-upload-password", "pw")));
    }

    #[test]
    fn intranet_mode_opens_admin_but_keeps_explicit_credentials_separate() {
        let auth = AuthService::new(DeployMode::Intranet, None, None, None);
        assert!(auth.is_intranet());
        assert!(auth.admin_enabled());
        assert!(!auth.upload_required());
        // 后台免密放行，但隐藏媒体的"显式管理员凭据"仍为空（匿名请求不算后台预览）
        assert!(auth.is_authenticated(Role::Admin, &HeaderMap::new()));
        assert!(!auth.has_explicit_credentials(Role::Admin, &HeaderMap::new()));
        // 内网模式忽略访客口令
        assert!(!auth.viewer_required());
        assert!(auth.is_authenticated(Role::Viewer, &HeaderMap::new()));
    }

    #[test]
    fn viewer_password_gates_viewer_role_when_configured() {
        // 未配置访客口令：浏览端开放
        let open = AuthService::new(DeployMode::Public, Some("adminpw".into()), None, None);
        assert!(!open.viewer_required());
        assert!(open.is_authenticated(Role::Viewer, &HeaderMap::new()));

        // 配置了访客口令：匿名 401，口令头 / Cookie 会话放行
        let gated = AuthService::new(
            DeployMode::Public,
            Some("adminpw".into()),
            None,
            Some("viewerpw".into()),
        );
        assert!(gated.viewer_required());
        assert!(!gated.is_authenticated(Role::Viewer, &HeaderMap::new()));
        assert!(
            gated.is_authenticated(Role::Viewer, &headers_with("x-viewer-password", "viewerpw"))
        );
        assert!(
            !gated.is_authenticated(Role::Viewer, &headers_with("x-viewer-password", "adminpw"))
        );
        // 管理员口令不能代替访客口令，反之亦然
        assert!(
            !gated.is_authenticated(Role::Admin, &headers_with("x-viewer-password", "viewerpw"))
        );
        let token = gated.login(Role::Viewer, "viewerpw").unwrap();
        let cookie = headers_with("cookie", &format!("{COOKIE_VIEWER}={token}"));
        assert!(gated.is_authenticated(Role::Viewer, &cookie));
        assert!(!gated.is_authenticated(Role::Admin, &cookie));
    }
}

#[cfg(test)]
mod rate_limit_tests {
    use super::*;

    #[test]
    fn login_lockout_is_isolated_per_ip() {
        let auth = AuthService::new(DeployMode::Public, Some("pw".into()), None, None);
        let ip_a: IpAddr = "10.0.0.1".parse().unwrap();
        let ip_b: IpAddr = "10.0.0.2".parse().unwrap();
        for _ in 0..MAX_LOGIN_FAILS {
            assert!(auth.login_from(Role::Admin, "bad", Some(ip_a)).is_err());
        }
        // A 被锁
        assert!(matches!(
            auth.login_from(Role::Admin, "pw", Some(ip_a)),
            Err(AppError::TooManyRequests(_))
        ));
        // B 不受影响
        assert!(auth.login_from(Role::Admin, "pw", Some(ip_b)).is_ok());
    }
}
