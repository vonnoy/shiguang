//! 客户端地址与协议识别：支持可信反向代理（SHIGUANG_TRUST_PROXY）下的
//! `X-Forwarded-For` 与 `X-Forwarded-Proto`，供限流 / 登录锁定 / 会话 Cookie Secure 判断使用。
//!
//! 安全原则：只有 TCP 对端地址落在可信代理列表里时才采信转发头；否则一律使用直连对端地址，
//! 防止客户端伪造 `X-Forwarded-For` 绕过限流或伪造 HTTPS。

use std::net::IpAddr;

use axum::http::HeaderMap;

/// 解析后的可信代理集合（IP 或 CIDR，IPv4 / IPv6 都支持）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustedProxies {
    entries: Vec<Cidr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Cidr {
    V4 { network: u32, prefix: u8 },
    V6 { network: u128, prefix: u8 },
}

impl TrustedProxies {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 可信代理规则条数（启动横幅展示用）。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 解析逗号分隔的 IP / CIDR 列表，例如 `127.0.0.1,172.16.0.0/12,::1`。
    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let mut entries = Vec::new();
        for part in raw.split(',') {
            let item = part.trim();
            if item.is_empty() {
                continue;
            }
            entries.push(Cidr::parse(item)?);
        }
        Ok(Self { entries })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        self.entries.iter().any(|cidr| cidr.contains(ip))
    }
}

impl Cidr {
    fn parse(raw: &str) -> anyhow::Result<Self> {
        let (addr_part, prefix_part) = match raw.split_once('/') {
            Some((a, p)) => (a.trim(), Some(p.trim())),
            None => (raw, None),
        };
        let addr: IpAddr = addr_part
            .parse()
            .map_err(|_| anyhow::anyhow!("SHIGUANG_TRUST_PROXY 包含非法地址：{raw}"))?;
        match addr {
            IpAddr::V4(v4) => {
                let prefix = match prefix_part {
                    Some(p) => p
                        .parse::<u8>()
                        .ok()
                        .filter(|p| *p <= 32)
                        .ok_or_else(|| anyhow::anyhow!("非法 IPv4 前缀长度：{raw}"))?,
                    None => 32,
                };
                Ok(Cidr::V4 {
                    network: u32::from(v4) & v4_mask(prefix),
                    prefix,
                })
            }
            IpAddr::V6(v6) => {
                let prefix = match prefix_part {
                    Some(p) => p
                        .parse::<u8>()
                        .ok()
                        .filter(|p| *p <= 128)
                        .ok_or_else(|| anyhow::anyhow!("非法 IPv6 前缀长度：{raw}"))?,
                    None => 128,
                };
                Ok(Cidr::V6 {
                    network: u128::from(v6) & v6_mask(prefix),
                    prefix,
                })
            }
        }
    }

    fn contains(&self, ip: IpAddr) -> bool {
        // IPv4-mapped IPv6（::ffff:127.0.0.1）按 IPv4 处理
        let ip = match ip {
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => IpAddr::V4(v4),
                None => IpAddr::V6(v6),
            },
            other => other,
        };
        match (self, ip) {
            (Cidr::V4 { network, prefix }, IpAddr::V4(v4)) => {
                u32::from(v4) & v4_mask(*prefix) == *network
            }
            (Cidr::V6 { network, prefix }, IpAddr::V6(v6)) => {
                u128::from(v6) & v6_mask(*prefix) == *network
            }
            _ => false,
        }
    }
}

fn v4_mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    }
}

fn v6_mask(prefix: u8) -> u128 {
    if prefix == 0 {
        0
    } else {
        u128::MAX << (128 - prefix)
    }
}

/// 请求的客户端信息（由 router 中间件写入 Request Extension）。
#[derive(Debug, Clone, Copy, Default)]
pub struct ClientInfo {
    /// 真实客户端 IP：直连对端；对端是可信代理时取 X-Forwarded-For 里的最右侧非可信地址。
    pub ip: Option<IpAddr>,
    /// 是否 HTTPS：直连 TLS 或可信代理声明 X-Forwarded-Proto: https。
    pub https: bool,
}

/// 根据直连对端、请求头与可信代理配置解析客户端信息。
pub fn resolve_client_info(
    peer: Option<IpAddr>,
    headers: &HeaderMap,
    direct_https: bool,
    trusted: &TrustedProxies,
) -> ClientInfo {
    let peer_trusted = peer.is_some_and(|ip| trusted.contains(ip));
    let https = direct_https || (peer_trusted && forwarded_proto_is_https(headers));
    let ip = if peer_trusted {
        forwarded_client_ip(headers, trusted).or(peer)
    } else {
        peer
    };
    ClientInfo { ip, https }
}

fn forwarded_proto_is_https(headers: &HeaderMap) -> bool {
    // 代理链可能追加多个值（如 "https, http"），最左侧是原始客户端协议
    let Some(raw) = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    raw.split(',')
        .next()
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
}

fn forwarded_client_ip(headers: &HeaderMap, trusted: &TrustedProxies) -> Option<IpAddr> {
    let mut hops: Vec<IpAddr> = Vec::new();
    for value in headers.get_all("x-forwarded-for") {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(',') {
            let s = part.trim();
            if s.is_empty() {
                continue;
            }
            // 允许带端口或方括号的写法：1.2.3.4:5678 / [::1]:5678
            if let Ok(ip) = parse_hop(s) {
                hops.push(ip);
            }
        }
    }
    // 从最右（离我们最近的代理）往左找第一个非可信地址；全部可信则取最左端
    for ip in hops.iter().rev() {
        if !trusted.contains(*ip) {
            return Some(*ip);
        }
    }
    hops.first().copied()
}

/// 解析 X-Forwarded-For 里的单个地址（兼容裸 IP、IP:端口、[IPv6]:端口）。
fn parse_hop(raw: &str) -> Result<IpAddr, ()> {
    if let Ok(ip) = raw.parse::<IpAddr>() {
        return Ok(ip);
    }
    if let Some(rest) = raw.strip_prefix('[') {
        let inside = rest.split(']').next().unwrap_or("");
        return inside.parse::<IpAddr>().map_err(|_| ());
    }
    // 只可能是 IPv4:port（裸 IPv6 已被上面的 parse 处理）
    if let Some((host, _port)) = raw.rsplit_once(':')
        && host.matches(':').count() == 0
    {
        return host.parse::<IpAddr>().map_err(|_| ());
    }
    Err(())
}

/// 校验写接口的跨站来源：同源、配置的 CORS Origin 或非浏览器客户端（无 Origin/Sec-Fetch-Site）放行；
/// 浏览器跨站请求（Origin 不匹配或 Sec-Fetch-Site: cross-site）拒绝。公网 / 内网免密下防 CSRF。
///
/// `uri_authority` 用于 HTTP/2 / HTTP/3：这些协议没有 `Host` 头，权威主机放在 URI authority（`:authority`）。
pub fn is_same_origin_write(
    headers: &HeaderMap,
    uri_authority: Option<&str>,
    allowed_origin: Option<&str>,
) -> bool {
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
        .or_else(|| {
            uri_authority
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
        });

    if let Some(origin) = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
    {
        let origin = origin.trim();
        if let Some(allowed) = allowed_origin
            && origin.eq_ignore_ascii_case(allowed.trim_end_matches('/'))
        {
            return true;
        }
        let origin_host = origin_host_port(origin);
        return match (origin_host, host) {
            (Some(o), Some(h)) => o.eq_ignore_ascii_case(&h),
            _ => false,
        };
    }

    if let Some(sfs) = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
    {
        // 浏览器同源请求 / 用户直接触发（地址栏、书签）放行；跨站一律拒绝
        return !matches!(sfs.as_str(), "cross-site");
    }

    // 没有浏览器来源头：curl / 脚本 / 测试客户端按原样放行（它们本来就能伪造任何头）
    true
}

fn origin_host_port(origin: &str) -> Option<String> {
    let (_scheme, rest) = origin.split_once("://")?;
    let host = rest.split('/').next().unwrap_or(rest);
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn cidr_parse_and_contains() {
        let trusted = TrustedProxies::parse("127.0.0.1, 172.16.0.0/12, 10.0.0.0/8, ::1").unwrap();
        assert!(trusted.contains("127.0.0.1".parse().unwrap()));
        assert!(trusted.contains("172.18.0.5".parse().unwrap()));
        assert!(trusted.contains("172.31.255.255".parse().unwrap()));
        assert!(!trusted.contains("172.32.0.1".parse().unwrap()));
        assert!(trusted.contains("10.1.2.3".parse().unwrap()));
        assert!(trusted.contains("::1".parse().unwrap()));
        // IPv4-mapped IPv6
        assert!(trusted.contains("::ffff:127.0.0.1".parse().unwrap()));
        assert!(
            TrustedProxies::parse("192.168.1.5/0")
                .unwrap()
                .contains("8.8.8.8".parse().unwrap())
        );
        assert!(TrustedProxies::parse("bad").is_err());
        assert!(TrustedProxies::parse("10.0.0.0/33").is_err());
        assert!(TrustedProxies::parse("::/129").is_err());
        assert!(TrustedProxies::default().is_empty());
    }

    #[test]
    fn only_trusted_peer_forwarded_headers_are_used() {
        let trusted = TrustedProxies::parse("127.0.0.1,172.18.0.0/16").unwrap();
        let h = headers(&[
            ("x-forwarded-for", "203.0.113.9, 172.18.0.2"),
            ("x-forwarded-proto", "https"),
        ]);

        // 不可信对端：忽略转发头
        let info = resolve_client_info(Some("198.51.100.7".parse().unwrap()), &h, false, &trusted);
        assert_eq!(info.ip, Some("198.51.100.7".parse().unwrap()));
        assert!(!info.https);

        // 可信代理：返回最右侧非可信地址，并识别 https
        let info = resolve_client_info(Some("127.0.0.1".parse().unwrap()), &h, false, &trusted);
        assert_eq!(info.ip, Some("203.0.113.9".parse().unwrap()));
        assert!(info.https);

        // 直连 TLS 不受转发头影响
        let info = resolve_client_info(
            Some("198.51.100.7".parse().unwrap()),
            &headers(&[]),
            true,
            &TrustedProxies::default(),
        );
        assert!(info.https);
    }

    #[test]
    fn forwarded_chain_all_trusted_or_garbage() {
        let trusted = TrustedProxies::parse("127.0.0.1,10.0.0.0/8").unwrap();
        let h = headers(&[("x-forwarded-for", "10.0.0.5, 127.0.0.1")]);
        let info = resolve_client_info(Some("127.0.0.1".parse().unwrap()), &h, false, &trusted);
        assert_eq!(info.ip, Some("10.0.0.5".parse().unwrap()));

        let h = headers(&[("x-forwarded-for", "garbage, [2001:db8::1]:443")]);
        let info = resolve_client_info(Some("127.0.0.1".parse().unwrap()), &h, false, &trusted);
        assert_eq!(info.ip, Some("2001:db8::1".parse().unwrap()));

        let h = headers(&[("x-forwarded-for", "not-an-ip")]);
        let info = resolve_client_info(Some("127.0.0.1".parse().unwrap()), &h, false, &trusted);
        assert_eq!(info.ip, Some("127.0.0.1".parse().unwrap()));
    }

    #[test]
    fn same_origin_write_guard() {
        // 同源
        assert!(is_same_origin_write(
            &headers(&[
                ("host", "photos.example.com"),
                ("origin", "https://photos.example.com")
            ]),
            None,
            None
        ));
        // 跨站
        assert!(!is_same_origin_write(
            &headers(&[
                ("host", "192.168.1.10:8787"),
                ("origin", "http://evil.example")
            ]),
            None,
            None
        ));
        // 配置的 CORS Origin 放行
        assert!(is_same_origin_write(
            &headers(&[
                ("host", "api.example.com"),
                ("origin", "https://viewer.example.com")
            ]),
            None,
            Some("https://viewer.example.com")
        ));
        // 没有 Origin：Sec-Fetch-Site 判定
        assert!(is_same_origin_write(
            &headers(&[("sec-fetch-site", "same-origin")]),
            None,
            None
        ));
        assert!(!is_same_origin_write(
            &headers(&[("sec-fetch-site", "cross-site")]),
            None,
            None
        ));
        // 非浏览器客户端（无 Origin、无 Sec-Fetch-Site）
        assert!(is_same_origin_write(&HeaderMap::new(), None, None));
        // 带端口的 Origin 比较
        assert!(is_same_origin_write(
            &headers(&[
                ("host", "127.0.0.1:8787"),
                ("origin", "http://127.0.0.1:8787")
            ]),
            None,
            None
        ));
        assert!(!is_same_origin_write(
            &headers(&[("host", "127.0.0.1:8787"), ("origin", "null")]),
            None,
            None
        ));
        // HTTP/2 / HTTP/3：没有 Host 头，使用 URI authority 判断同源
        assert!(is_same_origin_write(
            &headers(&[("origin", "https://photos.example.com")]),
            Some("photos.example.com"),
            None
        ));
        assert!(!is_same_origin_write(
            &headers(&[("origin", "https://evil.example")]),
            Some("photos.example.com"),
            None
        ));
    }
}
