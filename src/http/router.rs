//! 路由装配、前端静态资源托管、CORS、安全响应头与 HTTPS Alt-Svc。

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Context, Result};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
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
    /// 读取静态资源：返回（内容, Content-Type, ETag）。
    /// 嵌入模式直接借用编译进二进制的 `&'static [u8]`（零拷贝），ETag 按内容惰性计算并缓存；
    /// 目录模式每次读盘（改前端无需重启），ETag 用文件大小 + 修改时间。
    fn load(&self, rel: &str) -> Option<(Bytes, String, String)> {
        match self {
            WebAssets::Embedded => {
                let file = EmbeddedAssets::get(rel)?;
                let ctype = content_type(rel);
                let (data, etag) = match file.data {
                    Cow::Borrowed(bytes) => (Bytes::from_static(bytes), embedded_etag(rel, bytes)),
                    Cow::Owned(bytes) => {
                        let etag = content_etag(&bytes);
                        (Bytes::from(bytes), etag)
                    }
                };
                Some((data, ctype, etag))
            }
            WebAssets::Dir(dir) => {
                let full = dir.join(rel);
                let meta = std::fs::metadata(&full).ok()?;
                if !meta.is_file() {
                    return None;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let etag = format!("\"{:x}-{:x}\"", meta.len(), modified);
                let data = std::fs::read(&full).ok()?;
                Some((Bytes::from(data), content_type(rel), etag))
            }
        }
    }
}

/// 按内容计算静态资源 ETag（FNV-1a 64：非加密用途，只为 304 协商，计算很快）。
fn content_etag(data: &[u8]) -> String {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("\"{:x}-{:x}\"", data.len(), hash)
}

/// 嵌入资源 ETag 缓存：同一资源只算一次（release 嵌入内容在进程生命周期内不变）。
fn embedded_etag(rel: &str, data: &'static [u8]) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some(etag) = map.get(rel)
    {
        return etag.clone();
    }
    let etag = content_etag(data);
    if let Ok(mut map) = cache.lock() {
        map.insert(rel.to_string(), etag.clone());
    }
    etag
}

/// 判断 If-None-Match 是否命中当前 ETag（支持逗号列表、W/ 弱校验和 *）。
fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(raw) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    raw.split(',').any(|part| {
        let tag = part.trim();
        tag == "*" || tag == etag || tag.strip_prefix("W/").map(str::trim) == Some(etag)
    })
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
        // 文本类响应（HTML/JS/CSS/JSON）按 Accept-Encoding 自动 gzip / brotli 压缩；
        // 图片 / 视频等二进制类型由默认判定自动跳过，不会二次压缩或破坏 Range 流。
        .layer(CompressionLayer::new())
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
                // 跨域部署时前端用 credentials: 'include' 携带会话 Cookie（配合前端 client.ts）。
                // tower-http 要求 allow_credentials(true) 时不能配通配 Any，所以显式列出用到的请求头。
                .allow_credentials(true)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                ])
                .allow_headers([
                    header::ACCEPT,
                    header::AUTHORIZATION,
                    header::CONTENT_TYPE,
                    header::IF_NONE_MATCH,
                    header::IF_RANGE,
                    header::RANGE,
                    HeaderName::from_static("x-admin-password"),
                    HeaderName::from_static("x-request-id"),
                    HeaderName::from_static("x-upload-password"),
                    HeaderName::from_static("x-viewer-id"),
                    HeaderName::from_static("x-viewer-password"),
                ]);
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
/// 注入请求链路耗时追踪上下文，记录请求耗时（target `shiguang::timing`：所有 `/api/*` 请求
/// 记 info，超过 `SHIGUANG_SLOW_REQUEST_MS` 记 warn「慢请求」）。HTTPS 请求额外带 HSTS 响应头。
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
    // 路由模板（如 /api/media/{id}），聚合慢日志时比带 id 的原始路径更有用
    let route = req
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| path.clone());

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
    req.extensions_mut()
        .insert(crate::timing::RequestStarted(start));
    let mut resp =
        crate::timing::scope_request(request_id.clone(), state.config.slow_step_ms, next.run(req))
            .await;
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
        let duration = start.elapsed();
        let duration_ms = crate::timing::to_millis(duration);
        let duration_us = duration.as_micros() as u64;
        let slow_request_ms = state.config.slow_request_ms;
        let scheme = if client.https { "https" } else { "http" };
        let client_ip = client
            .ip
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "-".to_string());
        if slow_request_ms > 0 && duration >= std::time::Duration::from_millis(slow_request_ms) {
            tracing::warn!(
                target: "shiguang::timing",
                event = "http.request.slow",
                request_id = %request_id,
                http_method = %method,
                http_route = %route,
                http_target = %path,
                http_status = status,
                scheme,
                client_ip = %client_ip,
                duration_ms,
                duration_us,
                threshold_ms = slow_request_ms,
                "HTTP request exceeded slow threshold"
            );
        } else {
            tracing::info!(
                target: "shiguang::timing",
                event = "http.request.completed",
                request_id = %request_id,
                http_method = %method,
                http_route = %route,
                http_target = %path,
                http_status = status,
                scheme,
                client_ip = %client_ip,
                duration_ms,
                duration_us,
                "HTTP request completed"
            );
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
            // connect-src 只放行同源与前端用到的三个外部服务（每日语录、TV 天气），
            // 不再放开任意 http/https/ws 地址，降低脚本注入后的外传面。
            "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
             style-src 'self' 'unsafe-inline'; script-src 'self'; \
             connect-src 'self' https://v1.hitokoto.cn https://dummyjson.com https://api.open-meteo.com; \
             font-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'self'",
        ),
    );
    resp
}

/// 兜底 handler：托管前端资源 + SPA 路由回退。
async fn static_handler(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    let rel = if raw.is_empty() { "index.html" } else { raw };

    // 防目录穿越：拒绝 .. 段和反斜杠（Dir 模式下尤其重要）
    if rel.split('/').any(|seg| seg == ".." || seg.contains('\\')) {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    if let Some(resp) = serve_file(&state.web, rel, &headers) {
        return resp;
    }

    // SPA 路由回退：/media/42 这种没有扩展名的路径 → index.html；
    // 带扩展名但找不到的（/missing.js）正常 404，不把 HTML 当 JS 返回。
    let last = rel.rsplit('/').next().unwrap_or("");
    if !last.contains('.')
        && let Some(resp) = serve_file(&state.web, "index.html", &headers)
    {
        return resp;
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn serve_file(web: &WebAssets, rel: &str, req_headers: &HeaderMap) -> Option<Response> {
    let (data, ctype, etag) = web.load(rel)?;
    // Vite 产物 assets/ 带内容哈希 → 可以长缓存；index.html 每次回源，保证发版后马上拿到新资源
    let cache = if rel.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    // 条件请求命中：304 不带 body，省掉重复传输
    if etag_matches(req_headers, &etag) {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::CACHE_CONTROL, cache)
            .header(header::ETAG, etag)
            .body(Body::empty())
            .ok();
    }
    Some(
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, ctype)
            .header(header::CACHE_CONTROL, cache)
            .header(header::ETAG, etag)
            .body(Body::from(data))
            .unwrap_or_else(|_| {
                (StatusCode::INTERNAL_SERVER_ERROR, "build response failed").into_response()
            }),
    )
}
