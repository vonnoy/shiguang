//! 媒体相关接口：
//! - GET /api/media               时间轴游标分页
//! - GET /api/media/{id}          媒体详情
//! - GET /api/media/{id}/thumb    缩略图（JPEG，二进制流；支持 `?w=320|640|1280` 响应式档位）
//! - GET /api/media/{id}/file     原文件（支持 HTTP Range，视频拖进度条靠它）
//! - GET /api/media/{id}/view     浏览器可直接显示的版本（HEIC/HEVC 自动返回缓存代理；未就绪返回 202）
//! - POST /api/media/{id}/prepare 幂等触发显示代理生成，返回 {view_state}

use std::io::SeekFrom;
use std::path::Path as FsPath;
use std::time::UNIX_EPOCH;

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::api::response::{ApiResponse, ApiResult};
use crate::error::AppError;
use crate::models::{MediaDetail, MediaItem};
use crate::service::media::DEFAULT_LIMIT;
use crate::service::proxy;
use crate::state::AppState;
use crate::stream;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    /// 上一页返回的 next_cursor，原样带回
    pub cursor: Option<String>,
    /// 每页条数，默认 60，上限 200
    pub limit: Option<i64>,
    /// desc（默认，最新在前）或 asc（最早在前）
    pub direction: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MediaListResponse {
    pub items: Vec<MediaItem>,
    /// 为 null 表示没有下一页了
    pub next_cursor: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResult<MediaListResponse> {
    let _timing_step = crate::timing::Step::new("api::media::list");
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT);
    let desc = match q.direction.as_deref() {
        None | Some("desc") => true,
        Some("asc") => false,
        Some(other) => {
            return Err(AppError::BadRequest(format!(
                "direction 只能是 desc 或 asc，收到 {other}"
            )));
        }
    };

    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let exclude = if admin { None } else { viewer.as_deref() };
    let (rows, next_cursor) = state
        .services
        .media
        .list(q.cursor.as_deref(), limit, desc, exclude)
        .await?;
    let items = rows.into_iter().map(MediaItem::from).collect();
    Ok(ApiResponse::ok(MediaListResponse { items, next_cursor }))
}

pub async fn detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<MediaDetail> {
    let _timing_step = crate::timing::Step::new("api::media::detail");
    let media = &state.services.media;
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = media.get_for_viewer(id, viewer.as_deref(), admin).await?;
    // 带上"这张媒体出现在哪些已发布帖子里"
    let posts = state.services.post.refs_for_media(id).await?;
    // / 十一：照片的 Live Photo 伴生视频（iOS 配对行 或 Android 内嵌提取）
    let live_video = media.live_companion(&row).await?;
    Ok(ApiResponse::ok(MediaDetail::new(row, posts, live_video)))
}

/// 详情页左右箭头切换用的相邻媒体（排除当前设备隐藏的）。
pub async fn neighbors(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<crate::models::MediaNeighbors> {
    let _timing_step = crate::timing::Step::new("api::media::neighbors");
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    // 起始媒体本身对被隐藏设备也返回 404（与详情页一致）
    state
        .services
        .media
        .get_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let exclude = if admin { None } else { viewer.as_deref() };
    Ok(ApiResponse::ok(
        state.services.media.neighbors(id, exclude).await?,
    ))
}

#[derive(Debug, Deserialize)]
pub struct ThumbQuery {
    /// 响应式档位：320 / 640 / 1280（其它值 / 缺省 → 默认 480 缩略图）
    pub w: Option<String>,
}

pub async fn thumb(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<ThumbQuery>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::thumb");
    // 允许 Live Photo 伴生视频取缩略图；回收站/对该设备隐藏的 404
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = state
        .services
        .media
        .get_any_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let cache = "private, max-age=86400";

    // 响应式档位：懒生成到 thumbs/{id%256}/{id}@{w}.jpg，每个档位独立 ETag / 缓存。
    // 生成失败（例如缺 ffmpeg 的 HEIC / 视频）时回退到默认 480 缩略图。
    if let Some(width) = crate::service::thumbnail::parse_thumb_width(q.w.as_deref())
        && let Some(resp) = serve_thumb_tier(&state, &row, width, &headers).await?
    {
        return Ok(resp);
    }

    let etag = format!("\"{:x}-{:x}-{:x}\"", row.id, row.mtime, row.file_size);
    if etag_matches(&headers, &etag) {
        return Ok(Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .header(header::CACHE_CONTROL, cache)
            .body(Body::empty())?);
    }
    // 缩略图缺失时按需生成（singleflight 并发去重），自愈而不必等下次扫描
    let mut data = match row.thumb_path.as_deref() {
        Some(rel) => tokio::fs::read(state.config.data_dir.join(rel)).await.ok(),
        None => None,
    };
    if data.is_none() {
        let src = state.config.media_dir.join(&row.path);
        if src.is_file() {
            let kind = row.kind.clone();
            let orientation = if kind == "photo" {
                let src_meta = src.clone();
                tokio::task::spawn_blocking(move || {
                    crate::service::metadata::read_photo_meta(&src_meta).orientation
                })
                .await
                .unwrap_or(1)
            } else {
                1
            };
            let rel = format!("thumbs/{}/{}.jpg", id.rem_euclid(256), id);
            let out = state.config.data_dir.join(&rel);
            match state
                .services
                .thumbnail
                .generate_for(id, &kind, &src, orientation, &out)
                .await
            {
                Ok(()) => {
                    let _ = state.services.media.set_thumb_path(id, Some(&rel)).await;
                    data = tokio::fs::read(&out).await.ok();
                }
                Err(err) => {
                    tracing::warn!(media_id = id, error = %err, "按需生成缩略图失败");
                }
            }
        }
    }
    let data = data.ok_or(AppError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, cache),
            (header::ETAG, etag.as_str()),
        ],
        Bytes::from(data),
    )
        .into_response())
}

/// 按需返回响应式档位缩略图（320 / 640 / 1280）。
/// 文件不存在时从原图懒生成（singleflight：并发请求只解码一次）；生成失败返回 `None` 让调用方回退默认档。
async fn serve_thumb_tier(
    state: &AppState,
    row: &crate::models::MediaRow,
    width: u32,
    headers: &HeaderMap,
) -> Result<Option<Response>, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::thumb_tier");
    let cache = "private, max-age=86400";
    let rel = crate::service::thumbnail::tier_thumb_rel_path(row.id, width);
    let out = state.config.data_dir.join(&rel);
    if !out.is_file() {
        let src = state.config.media_dir.join(&row.path);
        if !src.is_file() {
            return Ok(None);
        }
        // 档位文件是同尺寸重新编码，需要重新读一次原图 EXIF 方向（只读文件头，很轻）
        let orientation = if row.kind == "photo" {
            let src_meta = src.clone();
            tokio::task::spawn_blocking(move || {
                crate::service::metadata::read_photo_meta(&src_meta).orientation
            })
            .await
            .unwrap_or(1)
        } else {
            1
        };
        match state
            .services
            .thumbnail
            .generate_for_tier(row.id, width, &row.kind, &src, orientation, &out)
            .await
        {
            Ok(()) => {}
            Err(err) => {
                tracing::warn!(
                    media_id = row.id,
                    width,
                    error = %err,
                    "按需生成响应式缩略图失败，回退默认缩略图"
                );
                return Ok(None);
            }
        }
    }
    let meta = match tokio::fs::metadata(&out).await {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // ETag 带上档位宽度：同一媒体的不同档位缓存互不干扰
    let etag = format!(
        "\"{:x}-{:x}-{:x}-{width}\"",
        row.id,
        meta.len(),
        modified_ns
    );
    if etag_matches(headers, &etag) {
        return Ok(Some(
            Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(header::ETAG, etag)
                .header(header::CACHE_CONTROL, cache)
                .body(Body::empty())?,
        ));
    }
    let Ok(data) = tokio::fs::read(&out).await else {
        return Ok(None);
    };
    Ok(Some(
        (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, cache),
                (header::ETAG, etag.as_str()),
            ],
            Bytes::from(data),
        )
            .into_response(),
    ))
}

/// 原文件流。支持单段 HTTP Range（206），视频播放器靠它 seek；HEAD 由 axum 自动路由到 GET 并去掉 body。
pub async fn file(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::file");
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = state
        .services
        .media
        .get_any_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let path = state.config.media_dir.join(&row.path);
    let etag = row_etag(&row);
    serve_file(&path, headers, None, Some(&etag)).await
}

/// 浏览器显示用流。浏览器兼容的媒体直接流原文件；
/// 需要代理（HEIC/HEVC 等）且有缓存就流缓存，没有就触发后台生成并返回 202。
pub async fn view(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::view");
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = state
        .services
        .media
        .get_any_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let etag = row_etag(&row);
    if !proxy::needs_proxy(&row) {
        let path = state.config.media_dir.join(&row.path);
        return serve_file(&path, headers, None, Some(&etag)).await;
    }
    if proxy::is_current_proxy(&row)
        && let Some(rel) = &row.proxy_path
    {
        let path = state.config.data_dir.join(rel);
        if path.is_file() {
            let resp = serve_file(&path, headers, None, Some(&etag)).await;
            state.services.proxy.touch_cached(rel).await;
            return resp;
        }
    }
    // 没有缓存：触发后台转码，前端轮询 /prepare 直到 ready
    match state.services.proxy.ensure_started(&row, false)? {
        proxy::ViewState::Ready => {
            if let Some(rel) = &row.proxy_path {
                let path = state.config.data_dir.join(rel);
                return serve_file(&path, headers, None, Some(&etag)).await;
            }
            let path = state.config.media_dir.join(&row.path);
            serve_file(&path, headers, None, Some(&etag)).await
        }
        proxy::ViewState::Pending => Ok((
            StatusCode::ACCEPTED,
            [(header::CACHE_CONTROL, "no-store")],
            ApiResponse::accepted(json!({ "status": "preparing", "view_state": "pending" })),
        )
            .into_response()),
        proxy::ViewState::Failed(msg) => Err(AppError::Unprocessable(msg)),
    }
}

#[derive(Debug, Deserialize)]
pub struct PrepareQuery {
    /// force=1/true 时忽略失败冷却，重新尝试生成
    pub force: Option<String>,
}

/// 幂等触发显示代理生成（不阻塞），返回当前 view_state（ready / pending / failed）。
pub async fn prepare(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<PrepareQuery>,
    headers: HeaderMap,
) -> ApiResult<Value> {
    let _timing_step = crate::timing::Step::new("api::media::prepare");
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = state
        .services
        .media
        .get_any_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let force = q
        .force
        .as_deref()
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes"));
    let view_state = state.services.proxy.ensure_started(&row, force)?;
    let progress = state.services.proxy.progress_for(id);
    let mut body = json!({
        "view_state": view_state.as_str(),
        "progress": progress,
    });
    if let proxy::ViewState::Failed(msg) = &view_state {
        body["error"] = json!(msg);
    }
    Ok(ApiResponse::ok(body))
}

/// Android Motion Photo 从 JPEG 提取出的实况视频（浏览器可播放的 MP4，支持 Range）。
pub async fn live_video(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::live_video");
    let viewer = crate::api::viewer_from_headers(&headers);
    let admin = crate::api::is_admin_request(&state, &headers);
    let row = state
        .services
        .media
        .get_any_for_viewer(id, viewer.as_deref(), admin)
        .await?;
    let rel = row.live_video_path.as_deref().ok_or(AppError::NotFound)?;
    let path = state.config.data_dir.join(rel);
    if !path.is_file() {
        return Err(AppError::NotFound);
    }
    let etag = row_etag(&row);
    serve_file(&path, headers, Some("video/mp4"), Some(&etag)).await
}

fn row_etag(row: &crate::models::MediaRow) -> String {
    format!("\"{:x}-{:x}-{:x}\"", row.id, row.mtime, row.file_size)
}

async fn serve_file(
    path: &FsPath,
    headers: HeaderMap,
    force_content_type: Option<&str>,
    etag_override: Option<&str>,
) -> Result<Response, AppError> {
    let _timing_step = crate::timing::Step::new("api::media::serve_file");
    let mut file = tokio::fs::File::open(path).await.map_err(|e| {
        tracing::warn!("打开媒体文件失败 {}：{e}", path.display());
        AppError::NotFound
    })?;
    let meta = file.metadata().await?;
    let len = meta.len();
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let etag = etag_override
        .map(str::to_string)
        .unwrap_or_else(|| format!("\"{:x}-{:x}\"", len, modified_ns));
    let cache = "private, max-age=86400";
    let ctype = force_content_type.map(str::to_string).unwrap_or_else(|| {
        mime_guess::from_path(path)
            .first_or_octet_stream()
            .essence_str()
            .to_string()
    });

    // 命中缓存：304 不带 body，但仍需 ETag/Cache-Control
    if etag_matches(&headers, &etag) {
        return Ok(Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .header(header::CACHE_CONTROL, cache)
            .header(header::ACCEPT_RANGES, "bytes")
            .body(Body::empty())?);
    }

    let range_header = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    // If-Range：只有客户端手里的版本仍与当前 ETag 一致时才按 Range 返回 206；
    // 不一致（文件已更新 / 代理重新生成）则退回 200 返回完整内容，避免拼出损坏的断点续传结果。
    let if_range_matches = headers
        .get(header::IF_RANGE)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|v| v.trim() == etag);
    let range = match range_header {
        Some(h) if if_range_matches => {
            stream::parse_range(h, len).map_err(|_| AppError::RangeNotSatisfiable(len))?
        }
        _ => None,
    };

    match range {
        Some((start, end)) => {
            file.seek(SeekFrom::Start(start)).await?;
            let body_len = end - start + 1;
            let body =
                Body::from_stream(ReaderStream::with_capacity(file.take(body_len), 64 * 1024));
            let resp = Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, ctype)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                .header(header::CONTENT_LENGTH, body_len)
                .header(header::CACHE_CONTROL, cache)
                .header(header::ETAG, etag.as_str())
                .body(body)?;
            Ok(resp)
        }
        None => {
            let body = Body::from_stream(ReaderStream::with_capacity(file, 64 * 1024));
            let resp = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, ctype)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, len)
                .header(header::CACHE_CONTROL, cache)
                .header(header::ETAG, etag.as_str())
                .body(body)?;
            Ok(resp)
        }
    }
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
