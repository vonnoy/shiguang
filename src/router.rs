//! 路由装配、前端静态资源托管、CORS、安全响应头与 HTTPS Alt-Svc。

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::api;
use crate::client_ip::resolve_client_info;
use crate::state::AppState;

/// 标记请求来自 HTTPS（或同端口 HTTP/3），用于给会话 Cookie 加 Secure。
#[derive(Clone, Copy)]
pub struct HttpsRequest;

/// 前端构建产物（web/dist）在编译期嵌入二进制。
/// rust-embed 在 debug 构建下自动改为运行时读磁盘，所以 `cargo run` 前要先 `npm run build` 一次；
/// release 构建才真正内嵌。
#[derive(RustEmbed)]
#[folder = "web/dist"]
struct EmbeddedAssets;

pub enum WebAssets {
    Embedded,
    Dir(PathBuf),
}

impl WebAssets {
    fn load(&self, rel: &str) -> Option<(Vec<u8>, String)> {
        match self {
            WebAssets::Embedded => {
                EmbeddedAssets::get(rel).map(|file| (file.data.to_vec(), content_type(rel)))
            }
            WebAssets::Dir(dir) => {
                let full = dir.join(rel);
                if !full.is_file() {
                    return None;
                }
                std::fs::read(&full)
                    .ok()
                    .map(|data| (data, content_type(rel)))
            }
        }
    }
}

fn content_type(rel: &str) -> String {
    let mime = mime_guess::from_path(rel).first_or_octet_stream();
    let mut s = mime.essence_str().to_string();
    if s.starts_with("text/")
        || s == "application/javascript"
        || s == "application/json"
        || s == "image/svg+xml"
    {
        s.push_str("; charset=utf-8");
    }
    s
}

pub fn build_router(state: AppState) -> Result<Router> {
    let app = Router::new()
        .nest("/api", api::router(state.clone()))
        .fallback(static_handler)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            request_context,
        ))
        .with_state(state.clone());

    // CORS 预留：默认不挂层（同源部署零跨域）。
    // 将来前端独立部署到别的域名/端口时，设 SHIGUANG_CORS_ALLOW_ORIGIN=https://前端域名 即可，
    // 业务代码和前端代码都不用改。
    let app = match state.config.cors_allow_origin.as_deref() {
        Some(origin) => {
            let hv = HeaderValue::from_str(origin)
                .with_context(|| format!("SHIGUANG_CORS_ALLOW_ORIGIN 不是合法 Origin：{origin}"))?;
            let cors = CorsLayer::new()
                .allow_origin(hv)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                ])
                .allow_headers(Any);
            app.layer(cors)
        }
        None => app,
    };
    Ok(app.layer(middleware::from_fn(security_headers)))
}

/// 供 HTTPS(HTTP/1.1 + HTTP/2) 使用的路由：附带 Alt-Svc，告知浏览器同端口 UDP 提供 HTTP/3。
pub fn build_https_router(state: AppState, h3_port: u16) -> Result<Router> {
    let alt_svc = HeaderValue::from_str(&format!("h3=\":{h3_port}\"; ma=86400"))
        .context("构造 Alt-Svc 响应头失败")?;
    let app = build_router(state)?
        .layer(axum::Extension(HttpsRequest))
        .layer(middleware::from_fn(
            move |req: axum::extract::Request, next: Next| {
                let alt_svc = alt_svc.clone();
                async move {
                    let mut resp = next.run(req).await;
                    resp.headers_mut()
                        .insert(HeaderName::from_static("alt-svc"), alt_svc);
                    resp
                }
            },
        ));
    Ok(app)
}

/// 为请求解析真实客户端地址 / HTTPS 状态（支持可信反向代理），并生成/透传 X-Request-Id、
/// 记录关键请求日志（写入类 info，查询类 debug）。HTTPS 请求额外带 HSTS 响应头。
async fn request_context(
    State(state): State<AppState>,
    mut req: axum::extract::Request,
    next: Next,
) -> Response {
    let request_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    let peer = req
        .extensions()
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip());
    let direct_https = req.extensions().get::<HttpsRequest>().is_some();
    let client = resolve_client_info(
        peer,
        req.headers(),
        direct_https,
        &state.config.trusted_proxies,
    );
    req.extensions_mut().insert(client);

    let start = Instant::now();
    let mut resp = next.run(req).await;
    if let Ok(v) = HeaderValue::from_str(&request_id) {
        resp.headers_mut()
            .insert(HeaderName::from_static("x-request-id"), v);
    }
    if client.https {
        resp.headers_mut().insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    if path.starts_with("/api/") {
        let status = resp.status().as_u16();
        let elapsed_ms = start.elapsed().as_millis();
        if method == Method::GET || method == Method::HEAD || method == Method::OPTIONS {
            tracing::debug!(request_id = %request_id, %method, %path, status, elapsed_ms, "请求完成");
        } else {
            tracing::info!(request_id = %request_id, %method, %path, status, elapsed_ms, "请求完成");
        }
    }
    resp
}

/// 给所有响应补安全响应头（静态页与 API 都生效）。
async fn security_headers(req: axum::extract::Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(self)"),
    );
    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
             style-src 'self' 'unsafe-inline'; script-src 'self'; \
             connect-src 'self' http: https: ws: wss:; font-src 'self' data:; \
             object-src 'none'; base-uri 'self'; frame-ancestors 'self'",
        ),
    );
    resp
}

/// 兜底 handler：托管前端资源 + SPA 路由回退。
async fn static_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    let rel = if raw.is_empty() { "index.html" } else { raw };

    // 防目录穿越：拒绝 .. 段和反斜杠（Dir 模式下尤其重要）
    if rel.split('/').any(|seg| seg == ".." || seg.contains('\\')) {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    if let Some(resp) = serve_file(&state.web, rel) {
        return resp;
    }

    // SPA 路由回退：/media/42 这种没有扩展名的路径 → index.html；
    // 带扩展名但找不到的（/missing.js）正常 404，不把 HTML 当 JS 返回。
    let last = rel.rsplit('/').next().unwrap_or("");
    if !last.contains('.')
        && let Some(resp) = serve_file(&state.web, "index.html")
    {
        return resp;
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn serve_file(web: &WebAssets, rel: &str) -> Option<Response> {
    let (data, ctype) = web.load(rel)?;
    // Vite 产物 assets/ 带内容哈希 → 可以长缓存；index.html 每次回源，保证发版后马上拿到新资源
    let cache = if rel.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Some(
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, ctype)
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(data))
            .unwrap_or_else(|_| {
                (StatusCode::INTERNAL_SERVER_ERROR, "build response failed").into_response()
            }),
    )
}
