//! HTTP/3（QUIC）服务：用 h3 + quinn 把同一个 axum Router 暴露在 UDP 上。
//! 支持流式上传、Range 媒体流与静态资源，和 HTTPS TCP 服务共享同一套路由与状态。

use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::{Context as _, Result};
use axum::Router;
use axum::body::Body;
use bytes::{Buf, Bytes};
use h3_quinn::quinn;
use http_body::{Body as HttpBody, Frame};
use http_body_util::BodyExt;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tower::ServiceExt;

/// HTTP/3 请求体：把 h3 的 RecvStream 适配成 http_body::Body 交给 axum。
struct H3RequestBody {
    recv: h3::server::RequestStream<h3_quinn::RecvStream, Bytes>,
}

impl HttpBody for H3RequestBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match self.recv.poll_recv_data(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(Some(mut buf))) => {
                let bytes = buf.copy_to_bytes(buf.remaining());
                Poll::Ready(Some(Ok(Frame::data(bytes))))
            }
            Poll::Ready(Ok(None)) => Poll::Ready(None),
            Poll::Ready(Err(err)) => Poll::Ready(Some(Err(std::io::Error::other(err.to_string())))),
        }
    }
}

/// 绑定 UDP 地址并启动 HTTP/3 服务，返回 (实际监听地址, 后台任务句柄)。
/// 收到 `shutdown` 信号后向所有 QUIC 连接发送 CONNECTION_CLOSE 并退出。
pub fn spawn(
    app: Router,
    addr: SocketAddr,
    cert_pem: &str,
    key_pem: &str,
    mut shutdown: tokio::sync::oneshot::Receiver<()>,
) -> Result<(SocketAddr, tokio::task::JoinHandle<()>)> {
    let server_config = quic_server_config(cert_pem, key_pem)?;
    let endpoint = quinn::Endpoint::server(server_config, addr)
        .with_context(|| format!("HTTP/3 UDP 端口 {addr} 绑定失败"))?;
    let local_addr = endpoint
        .local_addr()
        .with_context(|| format!("读取 HTTP/3 本地地址失败：{addr}"))?;

    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown => {
                    endpoint.close(0u32.into(), b"server shutdown");
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    break;
                }
                incoming = endpoint.accept() => {
                    let Some(incoming) = incoming else { break };
                    let app = app.clone();
                    tokio::spawn(async move {
                        match incoming.await {
                            Ok(conn) => {
                                let peer = conn.remote_address();
                                if let Err(err) = serve_connection(app, conn, peer).await {
                                    tracing::debug!(%peer, error = %err, "HTTP/3 连接结束");
                                }
                            }
                            Err(err) => tracing::debug!(error = %err, "HTTP/3 握手失败"),
                        }
                    });
                }
            }
        }
    });
    Ok((local_addr, handle))
}

#[allow(deprecated)]
fn quic_server_config(cert_pem: &str, key_pem: &str) -> Result<quinn::ServerConfig> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .context("解析 TLS 证书失败")?;
    if certs.is_empty() {
        anyhow::bail!("TLS 证书为空");
    }
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).context("解析 TLS 私钥失败")?;

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .context("初始化 TLS 1.3 配置失败")?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("加载 TLS 证书/私钥失败")?;
    tls.alpn_protocols = vec![b"h3".to_vec()];

    let quic_crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls)
        .map_err(|err| anyhow::anyhow!("QUIC TLS 配置失败：{err}"))?;
    let mut server_config = quinn::ServerConfig::with_crypto(Arc::new(quic_crypto));
    let mut transport = quinn::TransportConfig::default();
    let idle = quinn::IdleTimeout::try_from(Duration::from_secs(120))
        .map_err(|err| anyhow::anyhow!("QUIC idle timeout 配置失败：{err}"))?;
    transport.max_idle_timeout(Some(idle));
    // 限制单连接并发流数量，避免异常客户端耗尽内存
    transport.max_concurrent_bidi_streams(64u32.into());
    transport.max_concurrent_uni_streams(16u32.into());
    // BBR 拥塞控制更适合高丢包/家庭 Wi-Fi 链路
    transport.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
    server_config.transport_config(Arc::new(transport));
    server_config.max_incoming(256);
    Ok(server_config)
}

async fn serve_connection(app: Router, conn: quinn::Connection, peer: SocketAddr) -> Result<()> {
    tracing::debug!(%peer, "HTTP/3 连接已建立");
    let conn = h3_quinn::Connection::new(conn);
    let mut connection = h3::server::builder()
        .build(conn)
        .await
        .context("建立 HTTP/3 连接失败")?;
    loop {
        match connection.accept().await {
            Ok(Some(resolver)) => {
                let app = app.clone();
                tokio::spawn(async move {
                    if let Err(err) = handle_request(app, resolver, peer).await {
                        tracing::debug!(error = %err, "HTTP/3 请求处理失败");
                    }
                });
            }
            Ok(None) => return Ok(()),
            Err(err) => return Err(anyhow::anyhow!("HTTP/3 accept 失败：{err}")),
        }
    }
}

async fn handle_request(
    app: Router,
    resolver: h3::server::RequestResolver<h3_quinn::Connection, Bytes>,
    peer: SocketAddr,
) -> Result<()> {
    let (req, stream) = resolver
        .resolve_request()
        .await
        .context("读取 HTTP/3 请求失败")?;
    let (mut send, recv) = stream.split();
    let (parts, ()) = req.into_parts();
    let body = H3RequestBody { recv };
    let mut request = axum::http::Request::from_parts(parts, Body::new(body));
    request
        .extensions_mut()
        .insert(axum::extract::ConnectInfo(peer));

    let Ok(response) = app.oneshot(request).await;
    let (parts, mut body) = response.into_parts();
    send.send_response(axum::http::Response::from_parts(parts, ()))
        .await
        .context("发送 HTTP/3 响应头失败")?;

    while let Some(frame) = body.frame().await {
        let frame = frame.context("读取响应体失败")?;
        if let Ok(data) = frame.into_data() {
            send.send_data(data)
                .await
                .context("发送 HTTP/3 响应数据失败")?;
        }
    }
    send.finish().await.context("结束 HTTP/3 流失败")?;
    Ok(())
}
