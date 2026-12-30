//! 接口层：所有路由都挂在 /api 前缀下（router.rs 里 nest）。
//! handler 只负责解析参数、调 service、组装统一响应（`ApiResponse`），不写 SQL。

pub mod admin;
pub mod auto_collections;
pub mod collections;
pub mod discover;
pub mod feed;
pub mod hidden;
pub mod home;
pub mod interactions;
pub mod media;
pub mod posts;
pub mod response;
pub mod scan;
pub mod upload;
pub mod viewer;
pub mod watch;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::api::response::{ApiResponse, ApiResult};
use crate::client_ip::{ClientInfo, is_same_origin_write};
use crate::error::AppError;
use crate::service::auth::Role;
use crate::state::AppState;

/// 请求是否带有效后台管理员凭据（供隐藏媒体严格过滤时后台预览放行）。
/// 注意：内网免密不算管理员凭据，避免匿名浏览者绕过「不再显示这张」。
pub fn is_admin_request(state: &AppState, headers: &HeaderMap) -> bool {
    state
        .services
        .auth
        .has_explicit_credentials(Role::Admin, headers)
}

/// 从请求头 X-Viewer-Id 取设备标识（设备维度隐藏）。
/// 不合法/没带 → None（按"没有隐藏任何东西"处理；POST /api/hide 会强制要求合法值）。
pub fn viewer_from_headers(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("x-viewer-id")?.to_str().ok()?.trim();
    if raw.is_empty() || raw.len() > 64 {
        return None;
    }
    if !raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return None;
    }
    Some(raw.to_string())
}

/// 解析分页方向参数：`None` / `desc` → 倒序（最新在前），`asc` → 正序，其它值报 400。
pub fn parse_direction(raw: Option<&str>) -> Result<bool, AppError> {
    match raw {
        None | Some("desc") => Ok(true),
        Some("asc") => Ok(false),
        Some(other) => Err(AppError::BadRequest(format!(
            "direction 只能是 desc 或 asc，收到 {other}"
        ))),
    }
}

/// 浏览者写接口（隐藏 / 评论 / 回应 / 片单）的按 IP 限流中间件。
async fn write_rate_limit(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let ip = req.extensions().get::<ClientInfo>().and_then(|c| c.ip);
    if let Err(err) = state.services.write_limiter.check(ip) {
        return err.into_response();
    }
    next.run(req).await
}

/// 浏览端访问口令中间件：public 模式配置了 SHIGUANG_VIEWER_PASSWORD 时，
/// 浏览类接口要求有效的访客会话（Cookie 或 X-Viewer-Password 头）；未配置 / 内网模式直接放行。
async fn require_viewer(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if !state.services.auth.viewer_required()
        || state
            .services
            .auth
            .is_authenticated(Role::Viewer, req.headers())
    {
        return next.run(req).await;
    }
    AppError::Unauthorized("需要访问口令".to_string()).into_response()
}

/// 写接口跨站防护：非 GET/HEAD/OPTIONS 请求需要同源（或配置的 CORS Origin）；
/// 浏览器跨站表单 / 脚本请求返回 403，防止内网免密或匿名浏览接口被恶意网页 CSRF 利用。
async fn same_origin_guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return next.run(req).await;
    }
    let uri_authority = req.uri().authority().map(|a| a.as_str().to_string());
    if !is_same_origin_write(
        req.headers(),
        uri_authority.as_deref(),
        state.config.cors_allow_origin.as_deref(),
    ) {
        return AppError::Forbidden("跨站请求被拒绝".to_string()).into_response();
    }
    next.run(req).await
}

pub fn router(state: AppState) -> Router<AppState> {
    let write_routes = Router::new()
        .route("/hide", post(hidden::hide_media))
        .route("/hide/restore", post(hidden::restore_media))
        .route(
            "/interactions/{target_type}/{target_id}/comments",
            post(interactions::add_comment),
        )
        .route(
            "/interactions/{target_type}/{target_id}/reactions",
            post(interactions::toggle_reaction),
        )
        .route("/family/picks/{media_id}", post(interactions::toggle_pick))
        // 一起看：创建放映房间（写接口，按 IP 限流；其余只读 / WebSocket 路由在 viewer_routes）
        .route("/watch/rooms", post(watch::create))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            write_rate_limit,
        ));

    // 浏览端路由：可被访客口令统一保护（health / scan / viewer 登录 / admin / upload 除外）
    let viewer_routes = Router::new()
        .route("/home", get(home::overview))
        // 浏览者侧合集（只读）
        .route("/collections", get(collections::list))
        .route("/collections/{dimension}/{value}", get(collections::detail))
        .route(
            "/collections/{dimension}/{value}/media",
            get(collections::media),
        )
        .route("/feed", get(feed::feed))
        .route("/posts/{id}", get(posts::detail))
        // 自动合集（写路由在 write_routes 统一限流）
        .route("/auto-collections", get(auto_collections::list))
        .route("/auto-collections/{id}", get(auto_collections::detail))
        .route("/media", get(media::list))
        .route("/media/{id}", get(media::detail))
        .route("/media/{id}/neighbors", get(media::neighbors))
        .route("/media/{id}/thumb", get(media::thumb))
        .route("/media/{id}/file", get(media::file))
        .route("/media/{id}/live", get(media::live_video))
        // 浏览器显示代理（HEIC/HEVC 等）+ 归档 / 搜索 / TV 片单
        .route("/media/{id}/view", get(media::view))
        .route("/media/{id}/prepare", post(media::prepare))
        .route("/archive", get(discover::archive))
        .route("/search", get(discover::search))
        .route("/tv/playlist", get(discover::tv_playlist))
        // 一起看：房间信息与 WebSocket（控制密钥在 WS 查询参数 / 邀请链接 # 片段中）
        .route("/watch/rooms/{code}", get(watch::room))
        .route("/watch/rooms/{code}/ws", get(watch::ws))
        // 家庭互动：只读接口
        .route(
            "/interactions/{target_type}/{target_id}",
            get(interactions::summary),
        )
        .route("/family/picks", get(interactions::list_picks))
        .route("/family/activity", get(interactions::activity))
        .merge(write_routes)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_viewer,
        ));

    // 开放 / 各角色独立鉴权的路由
    let open_routes = Router::new()
        .route("/health", get(health))
        .route("/scan", get(scan::status).post(scan::trigger))
        .route("/viewer/session", get(viewer::session))
        .route("/viewer/login", post(viewer::login))
        .route("/viewer/logout", post(viewer::logout))
        // 整理者后台（口令中间件在 admin::router 里）
        .nest("/admin", admin::router(state.clone()))
        // 多端上传（路由在 upload::router 内，独立上传口令 + 秒传/重复检测）
        .nest("/upload", upload::router(state.clone()));

    Router::new()
        .merge(open_routes)
        .merge(viewer_routes)
        // /api 下不存在的路径返回 JSON 404，不能落到 SPA fallback 的 index.html
        .fallback(api_not_found)
        .layer(middleware::from_fn_with_state(state, same_origin_guard))
}

async fn health(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::health");
    let scan = state.services.scanner.snapshot();
    let db_path = state.config.db_path();
    let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    let wal_bytes = std::fs::metadata(format!("{}-wal", db_path.display()))
        .map(|m| m.len())
        .unwrap_or(0);
    let mut body = json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "git_sha": env!("SHIGUANG_GIT_SHA"),
        "build_epoch": env!("SHIGUANG_BUILD_EPOCH").parse::<u64>().unwrap_or(0),
        "db_bytes": db_bytes,
        "wal_bytes": wal_bytes,
        "scan_running": scan.running,
        "scan_processed": scan.processed,
        "scan_total": scan.total,
        "proxy_active": state.services.proxy.active_count(),
        "admin_enabled": state.services.auth.admin_enabled(),
        "upload_required": state.services.auth.upload_required(),
        "viewer_required": state.services.auth.viewer_required(),
    });
    // 目录绝对路径只对已认证的管理员暴露，避免局域网匿名探测本机目录结构
    if is_admin_request(&state, &headers) {
        body["media_dir"] = json!(state.config.media_dir);
        body["data_dir"] = json!(state.config.data_dir);
    }
    Ok(ApiResponse::ok(body))
}

async fn api_not_found() -> impl IntoResponse {
    let _timing_step = crate::timing::Step::new("api::api_not_found");
    AppError::NotFound
}
