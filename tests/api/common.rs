pub(crate) use std::path::Path;
pub(crate) use std::sync::Arc;
pub(crate) use std::time::Duration;

pub(crate) use axum::Router;
pub(crate) use axum::body::Body;
pub(crate) use axum::http::{HeaderMap, Request, StatusCode, header};
pub(crate) use http_body_util::BodyExt;
pub(crate) use image::{DynamicImage, ImageEncoder, Rgb, RgbImage};
pub(crate) use tempfile::TempDir;
pub(crate) use tower::ServiceExt;

pub(crate) use shiguang::config::Config;
pub(crate) use shiguang::service::scanner;
pub(crate) use shiguang::state::AppState;
pub(crate) use shiguang::{repository, router};

pub(crate) fn test_config(root: &Path) -> Config {
    let media_dir = root.join("media");
    // 和默认部署一致：数据目录（数据库 + 缩略图缓存）就在媒体目录里面，
    // 用来验证扫描器会按规范化路径跳过它
    let data_dir = media_dir.join("data");
    let web_dir = root.join("web");
    std::fs::create_dir_all(&media_dir).unwrap();
    std::fs::create_dir_all(data_dir.join("thumbs")).unwrap();
    std::fs::create_dir_all(&web_dir).unwrap();
    std::fs::write(
        web_dir.join("index.html"),
        "<!doctype html><title>shiguang spa</title>",
    )
    .unwrap();
    Config::for_test(
        std::fs::canonicalize(&media_dir).unwrap(),
        std::fs::canonicalize(&data_dir).unwrap(),
        Some(web_dir),
    )
}

pub(crate) async fn setup(config: Config) -> AppState {
    let pool = repository::db::connect(&config.db_path()).await.unwrap();
    repository::db::migrate(&pool).await.unwrap();
    AppState::new(Arc::new(config), pool)
}

pub(crate) async fn wait_scan(state: &AppState) -> scanner::ScanStatus {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let st = state.services.scanner.snapshot();
        if !st.running && st.started_at.is_some() {
            return st;
        }
        assert!(tokio::time::Instant::now() < deadline, "扫描超时");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

pub(crate) async fn request(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, Vec<u8>) {
    send_json(app, method, uri, headers, None).await
}

/// 可以带 JSON 请求体的请求
pub(crate) async fn send_json(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    json_body: Option<serde_json::Value>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let body = match json_body {
        Some(v) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let hdrs = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, hdrs, bytes)
}

/// URL 路径段百分号编码（中文标签名进 URL 用）
pub(crate) fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// 所有媒体的 path → id 映射
pub(crate) async fn media_ids_by_path(app: &Router) -> std::collections::HashMap<String, i64> {
    let list = get_json(app, "/api/media?limit=200&direction=asc").await;
    let mut map = std::collections::HashMap::new();
    for item in list["items"].as_array().unwrap() {
        let id = item["id"].as_i64().unwrap();
        let detail = get_json(app, &format!("/api/media/{id}")).await;
        map.insert(detail["path"].as_str().unwrap().to_string(), id);
    }
    map
}

/// 解包统一响应 {code, message, data}：断言 code == 0 并返回 data。
pub(crate) fn unwrap_data(v: serde_json::Value) -> serde_json::Value {
    assert_eq!(v["code"], 0, "响应 code 应为 0: {v}");
    assert_eq!(v["message"], "ok", "成功响应 message 应为 ok: {v}");
    v["data"].clone()
}

/// 从响应体字节解析并解包统一响应。
pub(crate) fn parse_data(body: &[u8]) -> serde_json::Value {
    unwrap_data(serde_json::from_slice(body).unwrap())
}

pub(crate) async fn get_json(app: &Router, uri: &str) -> serde_json::Value {
    let (status, _, body) = request(app, "GET", uri, &[]).await;
    assert_eq!(status, StatusCode::OK, "GET {uri} 返回 {status}");
    parse_data(&body)
}

pub(crate) fn write_jpeg(path: &Path, w: u32, h: u32, color: [u8; 3]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, Rgb(color)))
        .save(path)
        .unwrap();
}

pub(crate) fn write_png(path: &Path, w: u32, h: u32, color: [u8; 3]) {
    DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, Rgb(color)))
        .save(path)
        .unwrap();
}

pub(crate) async fn get_json_auth(app: &Router, uri: &str, password: &str) -> serde_json::Value {
    let (status, _, body) = request(app, "GET", uri, &[("X-Admin-Password", password)]).await;
    assert_eq!(status, StatusCode::OK, "GET {uri} 返回 {status}");
    parse_data(&body)
}

/// 翻完整个混合流（每页 page_size 条），返回 [(type, id)] 序列。
pub(crate) async fn crawl_feed(
    app: &Router,
    page_size: i64,
    direction: &str,
) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..50 {
        let mut uri = format!("/api/feed?limit={page_size}&direction={direction}");
        if let Some(c) = &cursor {
            uri.push_str(&format!("&cursor={c}"));
        }
        let page = get_json(app, &uri).await;
        for item in page["items"].as_array().unwrap() {
            out.push((
                item["type"].as_str().unwrap().to_string(),
                item["id"].as_i64().unwrap(),
            ));
        }
        match page["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_string()),
            None => return out,
        }
    }
    panic!("混合流翻页超过 50 页，可能有游标死循环");
}

pub(crate) async fn wait_auto_tag(app: &Router, password: &str) -> serde_json::Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let st = get_json_auth(app, "/api/admin/auto-tag", password).await;
        if st["running"] == false && st["finished_at"].is_number() {
            return st;
        }
        assert!(tokio::time::Instant::now() < deadline, "自动打标超时: {st}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// 断言文件名是 UUIDv7 + 指定扩展名。
pub(crate) fn assert_uuidv7_file_name(name: &str, ext: &str) {
    let stem = name
        .strip_suffix(ext)
        .unwrap_or_else(|| panic!("文件名 {name} 应以 {ext} 结尾"));
    let id = uuid::Uuid::parse_str(stem).unwrap_or_else(|e| panic!("{name} 不是 UUID: {e}"));
    assert_eq!(id.get_version_num(), 7, "{name} 应为 UUIDv7");
}

/// 项目自带的 ffmpeg/ffprobe；没有就跳过需要转码的测试。
pub(crate) fn ffmpeg_tools() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ff = root.join("tools/ffmpeg/ffmpeg.exe");
    let fp = root.join("tools/ffmpeg/ffprobe.exe");
    (ff.is_file() && fp.is_file()).then_some((ff, fp))
}

pub(crate) fn run_ffmpeg(ffmpeg: &Path, args: &[&str]) {
    let out = std::process::Command::new(ffmpeg)
        .args(args)
        .output()
        .expect("启动 ffmpeg 失败");
    assert!(
        out.status.success(),
        "ffmpeg 失败：{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

pub(crate) async fn wait_proxy_ready(app: &Router, id: i64) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let (status, _, body) =
            send_json(app, "POST", &format!("/api/media/{id}/prepare"), &[], None).await;
        assert_eq!(status, StatusCode::OK);
        let v = parse_data(&body);
        if v["view_state"] == "ready" {
            return v["view_state"].as_str().unwrap().to_string();
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "等待代理超时 media {id}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// 造一张带 DateTimeOriginal + GPS 的 JPEG（小端 TIFF，GPS 在 GPS IFD）。
pub(crate) fn jpeg_with_exif_gps(
    datetime: &str,
    lat_dms: [(u32, u32); 3],
    lon_dms: [(u32, u32); 3],
    lat_ref: &str,
    lon_ref: &str,
) -> Vec<u8> {
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(320, 240, Rgb([30, 140, 210])));
    let mut jpeg = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
    enc.write_image(img.as_bytes(), 320, 240, image::ExtendedColorType::Rgb8)
        .unwrap();

    let mut dt = datetime.as_bytes().to_vec();
    dt.push(0);
    assert_eq!(dt.len(), 20);

    // 布局（偏移是从 TIFF 头算起）：
    // [头 8] [IFD0 @8 两条 30 字节] [Exif IFD @38 一条 18 字节] [日期 @56 20 字节]
    // [GPS IFD @76 四条 54 字节] [纬度 3 个 RATIONAL @130] [经度 3 个 RATIONAL @154]
    const EXIF_IFD: u32 = 38;
    const DT_OFFSET: u32 = 56;
    const GPS_IFD: u32 = 76;
    const LAT_OFFSET: u32 = 130;
    const LON_OFFSET: u32 = 154;

    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    // IFD0：ExifIFDPointer(0x8769)、GPSInfoIFDPointer(0x8825)
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&0x8769u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&EXIF_IFD.to_le_bytes());
    tiff.extend_from_slice(&0x8825u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&GPS_IFD.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(tiff.len(), 38);
    // Exif IFD：DateTimeOriginal
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x9003u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&(dt.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&DT_OFFSET.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(tiff.len(), 56);
    tiff.extend_from_slice(&dt);
    assert_eq!(tiff.len(), 76);
    // GPS IFD（tag 升序）：1 LatitudeRef、2 Latitude、3 LongitudeRef、4 Longitude
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&2u32.to_le_bytes());
    let mut r = [0u8; 4];
    r[0] = lat_ref.as_bytes()[0];
    tiff.extend_from_slice(&r);
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&5u16.to_le_bytes());
    tiff.extend_from_slice(&3u32.to_le_bytes());
    tiff.extend_from_slice(&LAT_OFFSET.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&2u32.to_le_bytes());
    let mut r = [0u8; 4];
    r[0] = lon_ref.as_bytes()[0];
    tiff.extend_from_slice(&r);
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&5u16.to_le_bytes());
    tiff.extend_from_slice(&3u32.to_le_bytes());
    tiff.extend_from_slice(&LON_OFFSET.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(tiff.len(), 130);
    for (n, d) in lat_dms {
        tiff.extend_from_slice(&n.to_le_bytes());
        tiff.extend_from_slice(&d.to_le_bytes());
    }
    assert_eq!(tiff.len(), 154);
    for (n, d) in lon_dms {
        tiff.extend_from_slice(&n.to_le_bytes());
        tiff.extend_from_slice(&d.to_le_bytes());
    }
    assert_eq!(tiff.len(), 178);

    let mut app1 = Vec::new();
    app1.extend_from_slice(&[0xFF, 0xE1]);
    let seg_len = (2 + 6 + tiff.len()) as u16;
    app1.extend_from_slice(&seg_len.to_be_bytes());
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);

    let mut out = Vec::with_capacity(jpeg.len() + app1.len());
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// 造一张带最小 EXIF 的 JPEG（按 EXIF 规范：Orientation 在 IFD0，DateTimeOriginal 在 Exif IFD）。
/// 用来验证 kamadak-exif 的读取链路，不依赖外部 exiftool。
pub(crate) fn jpeg_with_exif(orientation: u16, datetime: &str) -> Vec<u8> {
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(320, 240, Rgb([10, 120, 200])));
    let mut jpeg = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
    enc.write_image(img.as_bytes(), 320, 240, image::ExtendedColorType::Rgb8)
        .unwrap();
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "JPEG 应以 SOI 开头");

    let mut dt = datetime.as_bytes().to_vec();
    dt.push(0);
    assert_eq!(dt.len(), 20, "EXIF 日期字符串含结尾 NUL 共 20 字节");

    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II"); // 小端
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 偏移 = 8
    // IFD0 @8：2 个条目（按 tag 升序）
    tiff.extend_from_slice(&2u16.to_le_bytes());
    // 条目 1：Orientation 0x0112 (SHORT，值内联在 4 字节字段的前 2 字节)
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&[0, 0]);
    // 条目 2：ExifIFDPointer 0x8769 → Exif IFD 在偏移 38（8 + 2 + 24 + 4）
    tiff.extend_from_slice(&0x8769u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes()); // LONG
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&38u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes()); // 没有下一个 IFD
    assert_eq!(tiff.len(), 38);
    // Exif IFD @38：1 个条目 DateTimeOriginal 0x9003，数据区在 38 + 2 + 12 + 4 = 56
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x9003u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes()); // ASCII
    tiff.extend_from_slice(&(dt.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&56u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes()); // 下一个 IFD
    assert_eq!(tiff.len(), 56);
    tiff.extend_from_slice(&dt);

    // APP1 段：FF E1 + 长度(大端，含长度字段自身 2 字节) + "Exif\0\0" + TIFF
    let mut app1 = Vec::new();
    app1.extend_from_slice(&[0xFF, 0xE1]);
    let seg_len = (2 + 6 + tiff.len()) as u16;
    app1.extend_from_slice(&seg_len.to_be_bytes());
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);

    // 插在 SOI 之后
    let mut out = Vec::with_capacity(jpeg.len() + app1.len());
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpeg[2..]);
    out
}

pub(crate) async fn multipart_upload(
    app: &Router,
    headers: &[(&str, &str)],
    filename: &str,
    bytes: &[u8],
    hash: Option<&str>,
) -> (StatusCode, HeaderMap, serde_json::Value) {
    let boundary = "----shiguang-opt-test";
    let mut body: Vec<u8> = Vec::new();
    if let Some(h) = hash {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"hash\"\r\n\r\n{h}\r\n")
                .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut builder = Request::builder().method("POST").uri("/api/upload").header(
        header::CONTENT_TYPE,
        format!("multipart/form-data; boundary={boundary}"),
    );
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let resp = app
        .clone()
        .oneshot(builder.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let hdrs = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json =
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or(serde_json::Value::Null);
    (status, hdrs, json)
}
