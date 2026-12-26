//! 边界与健壮性集成测试：Range / 条件请求、安全响应头、损坏备份导入、
//! 缺失文件重定位的路径穿越与魔数校验、同一媒体并发移入回收站。

use crate::common::*;

async fn send_raw(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let resp = app.clone().oneshot(req).await.unwrap();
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

#[tokio::test(flavor = "multi_thread")]
async fn range_if_range_and_security_headers() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 320, 240, [90, 140, 200]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;

    let ids = media_ids_by_path(&app).await;
    let id = ids["a.jpg"];
    let original = std::fs::read(media.join("a.jpg")).unwrap();
    let len = original.len();

    // 完整 GET：200 + 支持 Range + ETag + 缓存头
    let (status, hdrs, body) = request(&app, "GET", &format!("/api/media/{id}/file"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, original);
    assert_eq!(hdrs.get(header::ACCEPT_RANGES).unwrap(), "bytes");
    let etag = hdrs
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(etag.len() > 2);

    // 单段 Range：206 + Content-Range + 只返回请求的字节
    let (status, hdrs, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("Range", "bytes=0-9")],
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, original[..10]);
    assert_eq!(
        hdrs.get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
        format!("bytes 0-9/{len}")
    );

    // 超出文件范围：416 + Content-Range: bytes */<len>
    let (status, hdrs, _) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("Range", "bytes=99999999-")],
    )
    .await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        hdrs.get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
        format!("bytes */{len}")
    );

    // If-Range 不匹配：退回 200 返回完整内容（避免把不连续的片段拼在一起）
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("Range", "bytes=0-9"), ("If-Range", "\"stale-etag\"")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.len(), len);

    // If-Range 匹配：正常 206
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("Range", "bytes=0-9"), ("If-Range", etag.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, original[..10]);

    // If-None-Match 命中 ETag：304 无响应体
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("If-None-Match", etag.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());

    // /view 走同一个 serve_file：小图不需要代理，同样支持 Range
    let (status, hdrs, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/view"),
        &[("Range", "bytes=2-5")],
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, original[2..6]);
    assert_eq!(
        hdrs.get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
        format!("bytes 2-5/{len}")
    );

    // 静态资源与 API 都带安全响应头
    let csp = hdrs
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("frame-ancestors 'self'"), "{csp}");
    assert_eq!(hdrs.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(hdrs.get("x-frame-options").unwrap(), "SAMEORIGIN");
    let (status, hdrs, body) = request(&app, "GET", "/", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&body).contains("shiguang spa"));
    assert_eq!(hdrs.get("x-content-type-options").unwrap(), "nosniff");
    assert!(hdrs.get("permissions-policy").is_some());

    // /api 下未知路径返回 JSON 404（不能落到 SPA 的 index.html）
    let (status, hdrs, body) = request(&app, "GET", "/api/does-not-exist", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        hdrs.get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("application/json")
    );
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], 40401);
}

#[tokio::test(flavor = "multi_thread")]
async fn corrupted_backup_import_is_rejected_and_cleaned_up() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let backups_dir = config.backups_dir();
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    let req = Request::builder()
        .method("POST")
        .uri("/api/admin/backups/import")
        .header("X-Admin-Password", "pw")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(&b"definitely not a sgbackup file"[..]))
        .unwrap();
    let (status, _, body) = send_raw(&app, req).await;
    assert!(
        status.is_client_error(),
        "损坏备份应被拒绝，实际 {status}: {}",
        String::from_utf8_lossy(&body)
    );
    // 导入用的临时文件必须清理掉，不能在 backups 目录里残留
    let leftovers: Vec<String> = std::fs::read_dir(&backups_dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with(".import-"))
                .collect()
        })
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn relocate_missing_rejects_traversal_and_bad_magic() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 200, 150, [10, 20, 30]);
    write_jpeg(&media.join("b.jpg"), 200, 150, [40, 50, 60]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;

    // 把两个原文件移走再扫描：两条都应被标记为缺失
    std::fs::remove_file(media.join("a.jpg")).unwrap();
    std::fs::remove_file(media.join("b.jpg")).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert_eq!(missing.as_array().unwrap().len(), 2, "{missing}");

    let relocate = |id: i64, filename: &'static str, bytes: Vec<u8>| {
        let app = app.clone();
        async move {
            let boundary = "----sg-relocate-guard";
            let mut mp: Vec<u8> = Vec::new();
            mp.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: image/jpeg\r\n\r\n"
                )
                .as_bytes(),
            );
            mp.extend_from_slice(&bytes);
            mp.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            let req = Request::builder()
                .method("POST")
                .uri(format!("/api/admin/missing/{id}/relocate"))
                .header("X-Admin-Password", "pw")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(mp))
                .unwrap();
            let (status, _, body) = send_raw(&app, req).await;
            (status, String::from_utf8_lossy(&body).to_string())
        }
    };

    // 1) 数据库里的路径被篡改成带 `..`：接口必须拒绝，不能写到媒体目录之外
    sqlx::query("UPDATE media SET path = '../escape.jpg' WHERE id = ?")
        .bind(ids["a.jpg"])
        .execute(&state.pool)
        .await
        .unwrap();
    let (status, body) = relocate(ids["a.jpg"], "escape.jpg", vec![0xff, 0xd8, 0xff, 0xe0]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("原路径不合法"), "{body}");
    assert!(!media.parent().unwrap().join("escape.jpg").exists());

    // 2) 内容与扩展名不符（不是合法 JPEG 魔数）：拒绝且不留下文件
    let (status, body) =
        relocate(ids["b.jpg"], "b.jpg", b"<html>not an image</html>".to_vec()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("文件内容与扩展名不符"), "{body}");
    assert!(!media.join("b.jpg").exists());

    // 3) 换成合法的 JPEG 内容：重新定位成功，文件回到原路径
    let mut good = Vec::new();
    DynamicImage::ImageRgb8(RgbImage::from_pixel(120, 90, Rgb([90, 90, 90])))
        .write_to(
            &mut std::io::Cursor::new(&mut good),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let (status, body) = relocate(ids["b.jpg"], "b.jpg", good).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(media.join("b.jpg").is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_trash_of_same_media_is_safe() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("c.jpg"), 200, 150, [1, 2, 3]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let id = ids["c.jpg"];
    let uri = format!("/api/admin/media/{id}");
    let auth = [("X-Admin-Password", "pw")];

    // 同时发起两次「移入回收站」：不能 500，最终回收站里恰好只有这一条
    let (r1, r2) = tokio::join!(
        request(&app, "DELETE", &uri, &auth),
        request(&app, "DELETE", &uri, &auth),
    );
    assert!(!r1.0.is_server_error(), "第一次删除返回 {}", r1.0);
    assert!(!r2.0.is_server_error(), "第二次删除返回 {}", r2.0);

    let trash = get_json_auth(&app, "/api/admin/trash", "pw").await;
    let arr = trash.as_array().unwrap();
    assert_eq!(arr.len(), 1, "回收站应只有 1 条：{trash}");
    assert_eq!(arr[0]["id"].as_i64().unwrap(), id);
    assert!(!media.join("c.jpg").exists(), "原文件应已移出媒体目录");
}

#[tokio::test(flavor = "multi_thread")]
async fn responsive_thumbnail_tiers() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("big.jpg"), 1600, 1200, [30, 60, 90]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let id = ids["big.jpg"];

    // 默认档（无参数）：最长边 480
    let (status, _, body) = request(&app, "GET", &format!("/api/media/{id}/thumb"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    let img = image::load_from_memory(&body).unwrap();
    assert_eq!(img.width().max(img.height()), 480);

    // 三档响应式缩略图：各自最长边正确、ETag 独立、支持 304
    let mut etags = std::collections::HashSet::new();
    for w in [320u32, 640, 1280] {
        let (status, hdrs, body) =
            request(&app, "GET", &format!("/api/media/{id}/thumb?w={w}"), &[]).await;
        assert_eq!(status, StatusCode::OK, "w={w}");
        let img = image::load_from_memory(&body).unwrap();
        assert_eq!(img.width().max(img.height()), w, "w={w} 档位尺寸不对");
        let etag = hdrs
            .get(header::ETAG)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(etags.insert(etag.clone()), "各档位 ETag 应互不相同");
        let (status, _, body) = request(
            &app,
            "GET",
            &format!("/api/media/{id}/thumb?w={w}"),
            &[("If-None-Match", etag.as_str())],
        )
        .await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        assert!(body.is_empty());
    }

    // 非白名单档位：回退默认 480
    let (status, _, body) =
        request(&app, "GET", &format!("/api/media/{id}/thumb?w=999"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    let img = image::load_from_memory(&body).unwrap();
    assert_eq!(img.width().max(img.height()), 480);
}
