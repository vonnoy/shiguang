//! TLS 证书加载：优先使用 SHIGUANG_TLS_CERT / SHIGUANG_TLS_KEY 指定的证书，
//! 否则在 data/tls/ 下自动生成并持久化自签证书（SAN 含 localhost、127.0.0.1、::1、主机名与默认出口 IP）。

use std::net::{IpAddr, SocketAddr, UdpSocket};

use anyhow::{Context, Result, bail};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

use crate::config::Config;

pub struct TlsIdentity {
    pub cert_pem: String,
    pub key_pem: String,
    /// 证书来源说明（用于启动日志）
    pub source: String,
}

/// 安装 rustls 默认加密提供者（ring）。进程内只需调用一次，重复调用会忽略错误。
#[allow(deprecated)]
pub fn init_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// 读取用户提供的证书/私钥，或生成/复用 data/tls 下的自签证书。
pub fn load_or_generate(config: &Config) -> Result<TlsIdentity> {
    match (&config.tls_cert, &config.tls_key) {
        (Some(cert), Some(key)) => {
            let cert_pem = std::fs::read_to_string(cert)
                .with_context(|| format!("读取 TLS 证书失败：{}", cert.display()))?;
            let key_pem = std::fs::read_to_string(key)
                .with_context(|| format!("读取 TLS 私钥失败：{}", key.display()))?;
            validate_pem(&cert_pem, &key_pem)?;
            Ok(TlsIdentity {
                cert_pem,
                key_pem,
                source: format!("{} + {}", cert.display(), key.display()),
            })
        }
        (Some(_), None) | (None, Some(_)) => {
            bail!("SHIGUANG_TLS_CERT 和 SHIGUANG_TLS_KEY 必须同时设置")
        }
        (None, None) => {
            let dir = config.data_dir.join("tls");
            let cert_path = dir.join("cert.pem");
            let key_path = dir.join("key.pem");
            let meta_path = dir.join("meta.json");
            let names = expected_self_signed_names();
            let saved_meta = std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
            let meta_missing = saved_meta.is_none();
            let meta_matches = saved_meta.as_ref().is_some_and(|saved| saved == &names);
            if cert_path.is_file() && key_path.is_file() {
                let cert_pem = std::fs::read_to_string(&cert_path)
                    .with_context(|| format!("读取自签证书失败：{}", cert_path.display()))?;
                let key_pem = std::fs::read_to_string(&key_path)
                    .with_context(|| format!("读取自签私钥失败：{}", key_path.display()))?;
                if validate_pem(&cert_pem, &key_pem).is_ok() {
                    if meta_matches || meta_missing {
                        if meta_missing {
                            // 兼容旧版本证书：首次沿用并记录当前 SAN，避免升级后设备需要重新信任
                            let _ = std::fs::write(
                                &meta_path,
                                serde_json::to_string(&names).unwrap_or_default(),
                            );
                            tracing::info!("沿用已有自签证书并记录主机名/IP 元数据");
                        }
                        return Ok(TlsIdentity {
                            cert_pem,
                            key_pem,
                            source: format!("自签证书 {}", cert_path.display()),
                        });
                    }
                    tracing::info!("主机名或局域网 IP 已变化，重新生成自签证书");
                } else {
                    tracing::warn!(path = %cert_path.display(), "已有自签证书无效，重新生成");
                }
            }

            std::fs::create_dir_all(&dir).context("创建 TLS 目录失败")?;
            let (cert_pem, key_pem) = generate_self_signed(&names)?;
            std::fs::write(&cert_path, &cert_pem)
                .with_context(|| format!("写入自签证书失败：{}", cert_path.display()))?;
            std::fs::write(&key_path, &key_pem)
                .with_context(|| format!("写入自签私钥失败：{}", key_path.display()))?;
            let _ = std::fs::write(
                &meta_path,
                serde_json::to_string(&names).unwrap_or_default(),
            );
            Ok(TlsIdentity {
                cert_pem,
                key_pem,
                source: format!("自签证书 {}", cert_path.display()),
            })
        }
    }
}

fn validate_pem(cert_pem: &str, key_pem: &str) -> Result<()> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .context("TLS 证书 PEM 解析失败")?;
    if certs.is_empty() {
        bail!("TLS 证书为空");
    }
    let _key =
        PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).context("TLS 私钥 PEM 解析失败")?;
    Ok(())
}

fn expected_self_signed_names() -> Vec<String> {
    let mut names: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
    if let Ok(host) = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")) {
        let h = host.trim().to_ascii_lowercase();
        if !h.is_empty() {
            if !names.contains(&h) {
                names.push(h.clone());
            }
            names.push(format!("{h}.local"));
        }
    }
    if let Some(ip) = detect_export_ip() {
        let s = ip.to_string();
        if !names.contains(&s) {
            names.push(s);
        }
    }
    names
}

fn generate_self_signed(names: &[String]) -> Result<(String, String)> {
    let params = rcgen::CertificateParams::new(names.to_vec()).context("构造证书参数失败")?;
    let key_pair = rcgen::KeyPair::generate().context("生成 TLS 私钥失败")?;
    let cert = params.self_signed(&key_pair).context("生成自签证书失败")?;
    Ok((cert.pem(), key_pair.serialize_pem()))
}

/// 返回局域网出口 IP（供后台访问二维码使用）。
pub fn detect_lan_ip() -> Option<IpAddr> {
    detect_export_ip()
}

/// 通过 UDP connect 让系统选出默认出口网卡的本地 IP（不会真正发包）。
fn detect_export_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(SocketAddr::from(([8, 8, 8, 8], 80))).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip)
    }
}
