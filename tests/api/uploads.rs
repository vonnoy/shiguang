use crate::common::*;

/// 阶段八：多端上传 `POST /api/upload`。
/// 覆盖：文件夹相对路径落盘、无路径文件放 uploads/日期/、重名自动 -2、非法路径/不支持类型/数据目录拒绝、
/// 混合批次部分成功、上传后自动触发扫描入库。
#[tokio::test(flavor = "multi_thread")]
async fn phase8_upload_accepts_folder_and_single_files_and_triggers_scan() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    let data_dir = config.data_dir.clone();
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    // 准备合法 JPEG 字节（临时目录里生成后读回）
    let src = tmp.path().join("src.jpg");
    write_jpeg(&src, 320, 240, [30, 120, 200]);
    let jpeg_a = std::fs::read(&src).unwrap();
    write_jpeg(&src, 320, 240, [200, 120, 30]);
    let jpeg_b = std::fs::read(&src).unwrap();

    let boundary = "----shiguang-upload-test";
    async fn post_upload(
        app: &Router,
        boundary: &str,
        parts: &[(Option<&str>, &str, &[u8])],
    ) -> (StatusCode, serde_json::Value) {
        let mut body: Vec<u8> = Vec::new();
        for (path, filename, bytes) in parts {
            if let Some(p) = path {
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\n{p}\r\n"
                    )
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
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        let req = Request::builder()
            .method("POST")
            .uri("/api/upload")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        (
            status,
            serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .map(|v| v["data"].clone())
                .unwrap_or(serde_json::Value::Null),
        )
    }

    // 1) 文件夹上传（带相对路径） + 手机单文件（无路径 → uploads/日期/）
    let (status, json) = post_upload(
        &app,
        boundary,
        &[
            (Some("from-phone/海边/a.jpg"), "a.jpg", &jpeg_a),
            (None, "solo.JPG", &jpeg_b),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let uploaded = json["uploaded"].as_array().unwrap();
    assert_eq!(uploaded.len(), 2, "{json}");
    let rels: Vec<&str> = uploaded
        .iter()
        .map(|u| u["path"].as_str().unwrap())
        .collect();
    let folder_path = rels
        .iter()
        .find(|p| p.starts_with("from-phone/海边/") && p.ends_with(".jpg"))
        .unwrap_or_else(|| panic!("缺文件夹上传路径: {rels:?}"))
        .to_string();
    let solo_path = rels
        .iter()
        .find(|p| p.starts_with("uploads/") && p.ends_with(".JPG"))
        .unwrap_or_else(|| panic!("缺单文件上传路径: {rels:?}"))
        .to_string();
    assert_uuidv7_file_name(folder_path.rsplit('/').next().unwrap(), ".jpg");
    assert_uuidv7_file_name(solo_path.rsplit('/').next().unwrap(), ".JPG");
    assert!(media.join(&folder_path).is_file());
    assert!(media.join(&solo_path).is_file());
    // 没有残留 .part
    assert!(!media.join("uploads").join("x.part").exists());
    assert_eq!(json["errors"].as_array().unwrap().len(), 0);

    // 上传后自动触发扫描并入库
    let st = wait_scan(&state).await;
    assert_eq!(st.failed, 0);
    let list = get_json(&app, "/api/media?limit=50").await;
    let paths: Vec<String> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap().to_string())
        .collect();
    assert_eq!(paths.len(), 2, "两张上传的图片都应入库");
    let ids = media_ids_by_path(&app).await;
    assert!(ids.contains_key(&folder_path), "{ids:?}");
    assert!(ids.contains_key(&solo_path), "{ids:?}");

    // 2) 同名再传新内容（无路径）→ UUIDv7 新文件名，不覆盖
    let src_c = tmp.path().join("src_c.jpg");
    write_jpeg(&src_c, 320, 240, [5, 200, 90]);
    let jpeg_c = std::fs::read(&src_c).unwrap();
    let (status, json) = post_upload(&app, boundary, &[(None, "solo.JPG", &jpeg_c)]).await;
    assert_eq!(status, StatusCode::OK);
    let up = &json["uploaded"][0];
    let second = up["path"].as_str().unwrap();
    assert!(second.ends_with(".JPG"), "{json}");
    assert_ne!(second, solo_path.as_str());
    assert_uuidv7_file_name(second.rsplit('/').next().unwrap(), ".JPG");
    assert_eq!(std::fs::read(media.join(second)).unwrap(), jpeg_c);
    let st = wait_scan(&state).await;
    assert_eq!(st.failed, 0);
    assert_eq!(media_ids_by_path(&app).await.len(), 3);

    // 2.5) 重复内容：不再落盘，返回已有文件路径并标记 duplicate
    let (status, json) = post_upload(&app, boundary, &[(None, "again.jpg", &jpeg_a)]).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["duplicates"], 1, "{json}");
    let dup = &json["uploaded"][0];
    assert_eq!(dup["duplicate"], true, "{json}");
    assert_eq!(dup["path"].as_str().unwrap(), folder_path.as_str());
    assert!(dup["media_id"].as_i64().is_some(), "{json}");
    assert_eq!(json["errors"].as_array().unwrap().len(), 0);
    assert_eq!(
        media_ids_by_path(&app).await.len(),
        3,
        "重复内容不应新增媒体"
    );

    // 3) 非法路径 / 不支持类型 / 数据目录 / 隐藏目录 都在 errors 里返回；合法文件仍成功
    let src_d = tmp.path().join("src_d.jpg");
    write_jpeg(&src_d, 320, 240, [250, 10, 10]);
    let jpeg_d = std::fs::read(&src_d).unwrap();
    let (status, json) = post_upload(
        &app,
        boundary,
        &[
            (Some("../evil.jpg"), "evil.jpg", &jpeg_a),
            (Some("/abs/a.jpg"), "a.jpg", &jpeg_a),
            (Some(".hidden/a.jpg"), "a.jpg", &jpeg_a),
            (Some("data/thumbs/x.jpg"), "x.jpg", &jpeg_a),
            (None, "notes.txt", b"hello"),
            (Some("ok/fine.jpg"), "fine.jpg", &jpeg_d),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let uploaded = json["uploaded"].as_array().unwrap();
    assert_eq!(uploaded.len(), 1, "只有 ok/fine.jpg 应成功: {json}");
    let fine_path = uploaded[0]["path"].as_str().unwrap();
    assert!(
        fine_path.starts_with("ok/") && fine_path.ends_with(".jpg"),
        "{fine_path}"
    );
    assert_uuidv7_file_name(fine_path.rsplit('/').next().unwrap(), ".jpg");
    let errors = json["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 5, "{json}");
    let err_text: String = errors
        .iter()
        .map(|e| format!("{}:{}", e["original"], e["error"]))
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(err_text.contains(".."), "{err_text}");
    assert!(err_text.contains("绝对路径"), "{err_text}");
    assert!(err_text.contains("隐藏"), "{err_text}");
    assert!(err_text.contains("数据目录"), "{err_text}");
    assert!(err_text.contains("不支持的文件类型"), "{err_text}");
    // 被拒绝的路径不能留下文件
    assert!(!media.join("data/thumbs/x.jpg").exists());
    assert!(!media.join("notes.txt").exists());
    assert!(data_dir.join("thumbs").is_dir());
}

#[tokio::test(flavor = "multi_thread")]
async fn auth_cookie_sessions_and_upload_password_with_instant_upload() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("admin-pw".to_string());
    config.upload_password = Some("upload-pw".to_string());
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    // --- 后台：Cookie 登录 / 会话 / 退出 ---
    let (status, _hdrs, body) = send_json(
        &app,
        "POST",
        "/api/admin/login",
        &[],
        Some(serde_json::json!({ "password": "wrong" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (status, hdrs, _) = send_json(
        &app,
        "POST",
        "/api/admin/login",
        &[],
        Some(serde_json::json!({ "password": "admin-pw" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = hdrs
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("sg_admin_session="), "{set_cookie}");
    assert!(set_cookie.contains("HttpOnly"), "{set_cookie}");
    let admin_cookie = set_cookie.split(';').next().unwrap().to_string();
    let cookie_header = [("Cookie", admin_cookie.as_str())];
    let (status, _, _) = request(&app, "GET", "/api/admin/session", &cookie_header).await;
    assert_eq!(status, StatusCode::OK);
    // 后台 Cookie 不能替代上传口令
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/upload/check",
        &cookie_header,
        Some(serde_json::json!({ "hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // 退出后会话失效
    let (status, _, _) = send_json(&app, "POST", "/api/admin/logout", &cookie_header, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = request(&app, "GET", "/api/admin/session", &cookie_header).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // --- 上传：会话状态 / 未认证 401 / 登录 Cookie ---
    let (status, _, body) = request(&app, "GET", "/api/upload/session", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let s = parse_data(&body);
    assert_eq!(s["required"], true);
    assert_eq!(s["authenticated"], false);
    let (status, _, _) =
        multipart_upload(&app, &[("X-Upload-Password", "bad")], "a.jpg", b"x", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/upload/login",
        &[],
        Some(serde_json::json!({ "password": "upload-pw" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, hdrs, _) = send_json(
        &app,
        "POST",
        "/api/upload/login",
        &[],
        Some(serde_json::json!({ "password": "upload-pw" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let up_cookie = hdrs
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let up_headers = [("Cookie", up_cookie.as_str())];
    let (status, _, body) = request(&app, "GET", "/api/upload/session", &up_headers).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["authenticated"], true);

    // --- 上传 + 哈希校验 + 秒传预检查 + 重复复用 ---
    let src = tmp.path().join("up_src.jpg");
    write_jpeg(&src, 320, 240, [60, 150, 220]);
    let jpeg = std::fs::read(&src).unwrap();
    let hash = shiguang::service::hash::sha256_bytes(&jpeg);

    // 哈希不一致 -> 拒绝且不落盘
    let bad_hash = "0".repeat(64);
    let (status, _, json) =
        multipart_upload(&app, &up_headers, "bad.jpg", &jpeg, Some(&bad_hash)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json["data"]["errors"].as_array().unwrap().len(),
        1,
        "{json}"
    );
    assert!(
        json["data"]["errors"][0]["error"]
            .as_str()
            .unwrap()
            .contains("哈希")
    );
    let uploads_root = state.config.media_dir.join("uploads");
    let leftover = if uploads_root.exists() {
        walkdir::WalkDir::new(&uploads_root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .count()
    } else {
        0
    };
    assert_eq!(leftover, 0, "校验失败的文件不应留下任何文件");

    let (status, _, json) =
        multipart_upload(&app, &up_headers, "one.jpg", &jpeg, Some(&hash)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let up = &json["data"]["uploaded"][0];
    assert_eq!(up["duplicate"], false);
    assert_eq!(up["instant"], false);
    let first_path = up["path"].as_str().unwrap().to_string();
    assert!(state.config.media_dir.join(&first_path).is_file());
    let st = wait_scan(&state).await;
    assert_eq!(st.failed, 0);

    // 秒传预检查：已入库 -> exists + 对应 id/path
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/upload/check",
        &up_headers,
        Some(serde_json::json!({ "hash": hash })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let chk = parse_data(&body);
    assert_eq!(chk["exists"], true, "{chk}");
    assert_eq!(chk["file"]["instant"], true);
    assert_eq!(chk["file"]["path"], first_path.as_str());
    assert!(chk["file"]["media_id"].as_i64().is_some());

    // 直接再传同样内容：不再落盘，返回 duplicate 并复用已有路径
    let (status, _, json) =
        multipart_upload(&app, &up_headers, "two.jpg", &jpeg, Some(&hash)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["data"]["duplicates"], 1);
    let dup = &json["data"]["uploaded"][0];
    assert_eq!(dup["duplicate"], true);
    assert_eq!(dup["path"], first_path.as_str());
    let uploads_dir = state.config.media_dir.join("uploads");
    let file_count = walkdir::WalkDir::new(&uploads_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .count();
    assert_eq!(file_count, 1, "重复内容不应产生第二个文件");
}

#[tokio::test(flavor = "multi_thread")]
async fn chunked_upload_resume_cancel_quota_and_rate_limit() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.upload_rate_per_min = 2;
    let media = config.media_dir.clone();
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    let src = tmp.path().join("chunk_src.jpg");
    write_jpeg(&src, 800, 600, [40, 90, 180]);
    let bytes = std::fs::read(&src).unwrap();
    let hash = shiguang::service::hash::sha256_bytes(&bytes);
    let split = bytes.len() / 2;
    let boundary_helper = |app: &Router, req: Request<Body>| {
        let app = app.clone();
        async move {
            let resp = app.oneshot(req).await.unwrap();
            let status = resp.status();
            let body = resp.into_body().collect().await.unwrap().to_bytes();
            let json: serde_json::Value =
                serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
            (status, json)
        }
    };

    // init
    let (status, _, init_body) = send_json(
        &app,
        "POST",
        "/api/upload/chunk/init",
        &[],
        Some(serde_json::json!({
            "name": "chunk.jpg",
            "size": bytes.len(),
            "fingerprint": "fp-chunk-1",
            "hash": hash,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&init_body)
    );
    let init = parse_data(&init_body);
    let id = init["upload_id"].as_str().unwrap().to_string();
    assert_eq!(init["offset"], 0);

    // 上传前半片
    let (status, json) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{id}"))
            .header("X-Chunk-Offset", "0")
            .body(Body::from(bytes[..split].to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["data"]["offset"], split);

    // 同指纹重新 init → 断点续传，偏移为前半片
    let (status, _, again_body) = send_json(
        &app,
        "POST",
        "/api/upload/chunk/init",
        &[],
        Some(serde_json::json!({
            "name": "chunk.jpg",
            "size": bytes.len(),
            "fingerprint": "fp-chunk-1",
            "hash": hash,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let again = parse_data(&again_body);
    assert_eq!(again["upload_id"], id.as_str());
    assert_eq!(again["offset"], split);

    // 重发已写入的同一片（客户端超时重传）→ 幂等返回当前偏移
    let (status, json) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{id}"))
            .header("X-Chunk-Offset", "0")
            .body(Body::from(bytes[..split].to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["data"]["offset"], split);

    // 偏移不连续且内容不同 → 409 Conflict，客户端重新 init 对齐偏移后续传
    let (status, _) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{id}"))
            .header("X-Chunk-Offset", "0")
            .body(Body::from(bytes[split..].to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 上传后半片并完成
    let (status, json) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{id}"))
            .header("X-Chunk-Offset", split.to_string())
            .body(Body::from(bytes[split..].to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["data"]["offset"], bytes.len());

    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/upload/chunk/{id}/complete"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let done = parse_data(&body);
    assert_eq!(done["uploaded"][0]["duplicate"], false);
    let first_path = done["uploaded"][0]["path"].as_str().unwrap().to_string();
    assert!(media.join(&first_path).is_file());
    let st = wait_scan(&state).await;
    assert_eq!(st.failed, 0);

    // 分片上传同样支持重复复用
    let (status, _, dup_body) = send_json(
        &app,
        "POST",
        "/api/upload/chunk/init",
        &[],
        Some(serde_json::json!({
            "name": "dup.jpg",
            "size": bytes.len(),
            "fingerprint": "fp-chunk-2",
            "hash": hash,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let dup_body = parse_data(&dup_body);
    let dup_id = dup_body["upload_id"].as_str().unwrap().to_string();
    let (status, _) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{dup_id}"))
            .header("X-Chunk-Offset", "0")
            .body(Body::from(bytes.clone()))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/upload/chunk/{dup_id}/complete"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let dup = parse_data(&body);
    assert_eq!(dup["uploaded"][0]["duplicate"], true);
    assert_eq!(dup["uploaded"][0]["path"], first_path.as_str());

    // 取消分片上传清理会话与临时文件
    let (status, _, cancel_body) = send_json(
        &app,
        "POST",
        "/api/upload/chunk/init",
        &[],
        Some(serde_json::json!({
            "name": "cancel.jpg",
            "size": 100000,
            "fingerprint": "fp-chunk-3",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cancel_body = parse_data(&cancel_body);
    let cancel_id = cancel_body["upload_id"].as_str().unwrap().to_string();
    let (status, _) = boundary_helper(
        &app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/upload/chunk/{cancel_id}"))
            .header("X-Chunk-Offset", "0")
            .body(Body::from(vec![1u8; 10]))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/upload/chunk/{cancel_id}"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/upload/chunk/{cancel_id}/complete"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 单 IP 限流（每分钟 2 次；测试请求不带 ConnectInfo 时中间件跳过，直接测服务）
    let ip: std::net::IpAddr = "192.168.1.50".parse().unwrap();
    assert!(state.services.upload.check_rate(Some(ip)).is_ok());
    assert!(state.services.upload.check_rate(Some(ip)).is_ok());
    assert!(matches!(
        state.services.upload.check_rate(Some(ip)),
        Err(shiguang::error::AppError::TooManyRequests(_))
    ));

    // 容量配额：配一个极小配额，上传返回错误项
    let tmp2 = TempDir::new().unwrap();
    let mut cfg2 = test_config(tmp2.path());
    cfg2.storage_quota_bytes = 10;
    let state2 = setup(cfg2).await;
    let app2 = router::build_router(state2.clone()).unwrap();
    let src2 = tmp2.path().join("small.jpg");
    write_jpeg(&src2, 100, 80, [1, 2, 3]);
    let small = std::fs::read(&src2).unwrap();
    let (status, _, json) = multipart_upload(&app2, &[], "over.jpg", &small, None).await;
    assert_eq!(status, StatusCode::OK);
    let err = json["data"]["errors"][0]["error"].as_str().unwrap_or("");
    assert!(err.contains("配额"), "{json}");
}
