//! 整理者后台接口（所有路径都在 /api/admin 下，统一经过口令校验中间件）。
//!
//! 权限边界：
//! - 启动时没设 SHIGUANG_ADMIN_PASSWORD → 整个后台"不存在"（所有 /api/admin/* 返回 404）
//! - 口令登录后签发短期 HttpOnly Cookie 会话；仍兼容 `X-Admin-Password` 请求头
//! - 比较用恒定时间算法，按 IP + 角色连续失败会短时锁定
//!
//! 子模块：`tags`（标签/队列/打标）、`auto_tag`（打标任务/地点）、`collections`（合集/自动合集）、
//! `posts`（帖子）、`data`（隐藏/回收站/健康/备份/缺失/相似/重复）。

mod auto_tag;
mod collections;
mod data;
mod posts;
mod tags;

use axum::extract::{DefaultBodyLimit, Extension, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::response::{ApiResponse, ApiResult};
use crate::client_ip::ClientInfo;
use crate::error::AppError;
use crate::service::auth::{Role, clear_cookie, session_cookie};
use crate::state::AppState;

pub fn router(state: AppState) -> Router<AppState> {
    let protected = Router::new()
        .route("/session", get(session))
        .route("/tags", get(tags::list_tags).post(tags::create_tag))
        .route("/tags/{id}", delete(tags::delete_tag))
        // 标签合并 / 自动打标
        .route("/tags/merge", post(tags::merge_tags))
        .route(
            "/auto-tag",
            get(auto_tag::auto_tag_status).post(auto_tag::start_auto_tag),
        )
        .route("/auto-tag/clear", post(auto_tag::clear_auto_tags))
        // 候选地点 / 地点映射表整表保存
        .route("/places/candidates", get(auto_tag::place_candidates))
        .route("/places", put(auto_tag::save_places))
        // 回收站 / 数据巡检 / 健康概览
        .route("/trash", get(data::list_trash).delete(data::empty_trash))
        .route("/trash/{id}", delete(data::purge_trash))
        .route("/trash/{id}/restore", post(data::restore_trash))
        .route("/health", get(data::health))
        .route("/duplicates", get(data::list_duplicates))
        .route("/similar", get(data::list_similar))
        .route("/media/trash", post(data::batch_trash))
        .route(
            "/backups",
            get(data::list_backups).post(data::create_backup),
        )
        .route(
            "/backups/import",
            post(data::import_backup).layer(DefaultBodyLimit::disable()),
        )
        .route("/backups/{name}", delete(data::delete_backup))
        .route("/backups/{name}/download", get(data::download_backup))
        .route("/backups/{name}/restore", post(data::restore_backup))
        .route("/missing", get(data::list_missing))
        .route("/missing/{id}", delete(data::remove_missing))
        .route(
            "/missing/{id}/relocate",
            post(data::relocate_missing).layer(DefaultBodyLimit::disable()),
        )
        .route("/queue", get(tags::queue))
        .route("/media/tags", post(tags::batch_tag))
        .route(
            "/collections/{dimension}/{value}",
            get(collections::admin_collection).put(collections::update_collection),
        )
        .route("/posts", get(posts::list_posts).post(posts::create_post))
        .route(
            "/posts/{id}",
            get(posts::get_post)
                .put(posts::update_post)
                .delete(posts::delete_post),
        )
        .route("/posts/{id}/media", post(posts::add_post_media))
        .route("/posts/{id}/publish", post(posts::publish_post))
        .route("/posts/{id}/unpublish", post(posts::unpublish_post))
        // 被隐藏列表（按原因分组）/ 恢复 / 真删媒体 / 自动合集固定与忽略
        .route("/hidden", get(data::list_hidden))
        .route(
            "/hidden/{viewer_id}/{media_id}",
            delete(data::restore_hidden),
        )
        .route("/media/{id}", delete(data::delete_media))
        .route("/auto-collections", get(collections::list_auto_collections))
        .route(
            "/auto-collections/{id}/pin",
            post(collections::pin_auto_collection),
        )
        .route(
            "/auto-collections/{id}/ignore",
            post(collections::ignore_auto_collection),
        )
        // 除登录/登出外，整个后台路由统一挂口令校验
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));
    Router::new()
        .route("/login", post(login))
        .route("/logout", post(logout))
        .merge(protected)
}

#[derive(Debug, Deserialize)]
struct PasswordBody {
    password: String,
}

/// 口令登录，成功后下发 HttpOnly 会话 Cookie。
async fn login(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    Json(body): Json<PasswordBody>,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::admin::login");
    let client = client.map(|Extension(c)| c).unwrap_or_default();
    let token = state
        .services
        .auth
        .login_from(Role::Admin, &body.password, client.ip)?;
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    let cookie = session_cookie(Role::Admin, &token, client.https);
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(resp)
}

/// 退出登录：注销会话并清除 Cookie。
async fn logout(
    State(state): State<AppState>,
    client: Option<Extension<ClientInfo>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let _timing_step = crate::timing::Step::new("api::admin::logout");
    let https = client.map(|Extension(c)| c.https).unwrap_or(false);
    state.services.auth.logout(Role::Admin, &headers);
    let mut resp = ApiResponse::ok(json!({ "ok": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&clear_cookie(Role::Admin, https)) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

async fn require_admin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if !state.services.auth.admin_enabled() {
        // 没配置口令 = 后台关闭，对外表现成路径不存在
        return AppError::NotFound.into_response();
    }
    if !state
        .services
        .auth
        .is_authenticated(Role::Admin, req.headers())
    {
        return AppError::Unauthorized("整理者口令不正确".to_string()).into_response();
    }
    next.run(req).await
}

async fn session(State(state): State<AppState>) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::admin::session");
    Ok(ApiResponse::ok(json!({
        "ok": true,
        "open": state.services.auth.is_intranet(),
    })))
}

#[cfg(test)]
mod tests {
    use crate::service::auth::constant_time_eq;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"sec"));
        assert!(constant_time_eq(b"", b""));
    }
}
