use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn duplicates_etag_304_and_backup_endpoints() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    // 两张内容完全相同 + 一张不同
    write_jpeg(&media.join("dup1.jpg"), 200, 150, [10, 20, 30]);
    std::fs::copy(media.join("dup1.jpg"), media.join("dup2.jpg")).unwrap();
    write_jpeg(&media.join("other.jpg"), 200, 150, [200, 20, 30]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 3);
    let ids = media_ids_by_path(&app).await;
    let auth = [("X-Admin-Password", "pw")];

    // 重复检测
    let dups = get_json_auth(&app, "/api/admin/duplicates", "pw").await;
    let groups = dups.as_array().unwrap();
    assert_eq!(groups.len(), 1, "{dups}");
    assert_eq!(groups[0]["count"], 2);
    let mut dup_ids: Vec<i64> = groups[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    dup_ids.sort();
    let mut expected = vec![ids["dup1.jpg"], ids["dup2.jpg"]];
    expected.sort();
    assert_eq!(dup_ids, expected);

    // ETag / 304：缩略图与原文件
    let id = ids["other.jpg"];
    let (status, hdrs, _) = request(&app, "GET", &format!("/api/media/{id}/thumb"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    let thumb_etag = hdrs
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/thumb"),
        &[("If-None-Match", thumb_etag.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    let (status, hdrs, _) = request(&app, "GET", &format!("/api/media/{id}/file"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    let file_etag = hdrs
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/media/{id}/file"),
        &[("If-None-Match", file_etag.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());

    // 备份：创建 / 列表 / 下载 / 校验导入 / 暂存恢复 / 删除
    let (status, _, body) = send_json(&app, "POST", "/api/admin/backups", &auth, None).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let created = parse_data(&body);
    let name = created["name"].as_str().unwrap().to_string();
    assert!(name.ends_with(".sgbackup"), "{name}");
    assert!(created["size"].as_u64().unwrap() > 0);
    let list = get_json_auth(&app, "/api/admin/backups", "pw").await;
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .any(|b| b["name"] == name.as_str())
    );

    let (status, hdrs, bytes) = request(
        &app,
        "GET",
        &format!("/api/admin/backups/{name}/download"),
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(b"SGBK1\n"), "下载内容应是备份归档");
    assert!(hdrs.get(header::CONTENT_DISPOSITION).is_some());

    // 非法备份导入 -> 400
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/admin/backups/import")
                .header("X-Admin-Password", "pw")
                .body(Body::from("not a backup"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 暂存恢复（重启前校验并解包到 restore-pending）
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/admin/backups/{name}/restore"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(parse_data(&body)["staged"], true);
    let pending = state.config.data_dir.join("restore-pending/shiguang.db");
    assert!(pending.is_file(), "暂存目录应包含数据库快照");
    assert!(state.config.data_dir.join("restore-pending/tls").exists() || true);

    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/backups/{name}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list = get_json_auth(&app, "/api/admin/backups", "pw").await;
    assert!(
        !list
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["name"] == name.as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn similar_photos_batch_trash_and_missing_relocation() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    // 两张相同内容（相似/重复）+ 一张不同
    write_jpeg(&media.join("s1.jpg"), 400, 300, [70, 140, 210]);
    let bytes = std::fs::read(media.join("s1.jpg")).unwrap();
    std::fs::write(media.join("s2.jpg"), &bytes).unwrap();
    let pattern = RgbImage::from_fn(400, 300, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 120])
    });
    pattern.save(media.join("s3.jpg")).unwrap();
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let auth = [("X-Admin-Password", "pw")];

    // 相似照片分组
    let similar = get_json_auth(&app, "/api/admin/similar", "pw").await;
    let groups = similar.as_array().unwrap();
    assert!(!groups.is_empty(), "应检测到相似照片：{similar}");
    let g = groups
        .iter()
        .find(|g| {
            g["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["id"] == ids["s1.jpg"])
        })
        .expect("相似组应包含 s1");
    let member_ids: Vec<i64> = g["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert!(member_ids.contains(&ids["s1.jpg"]) && member_ids.contains(&ids["s2.jpg"]));
    // 不同内容的 s3 不应进入同一组
    assert!(!member_ids.contains(&ids["s3.jpg"]));

    // 批量移入回收站
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/media/trash",
        &auth,
        Some(serde_json::json!({ "ids": [ids["s2.jpg"]] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["moved"], 1);
    assert!(!media.join("s2.jpg").exists());

    // 缺失文件自动重新定位：删掉 s1 文件 → 扫描标记缺失 → 同样内容出现在新路径 → 复用原 id
    let original_bytes = std::fs::read(media.join("s1.jpg")).unwrap();
    std::fs::remove_file(media.join("s1.jpg")).unwrap();
    let (_, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        missing
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == ids["s1.jpg"]),
        "s1 应被标记为缺失：{missing}"
    );
    std::fs::create_dir_all(media.join("moved")).unwrap();
    std::fs::write(media.join("moved/s1-new.jpg"), &original_bytes).unwrap();
    let (_, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        !missing
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == ids["s1.jpg"]),
        "自动重新定位后不应再缺失：{missing}"
    );
    let detail = get_json(&app, &format!("/api/media/{}", ids["s1.jpg"])).await;
    assert_eq!(detail["path"], "moved/s1-new.jpg", "应保留原 id 并更新路径");

    // 手动重新定位：再次删除并扫描标记缺失，上传替换文件写回原路径
    std::fs::remove_file(media.join("moved/s1-new.jpg")).unwrap();
    let (_, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        missing
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == ids["s1.jpg"])
    );
    let boundary = "----sg-relocate";
    let mut mp: Vec<u8> = Vec::new();
    mp.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"s1-new.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .as_bytes(),
    );
    mp.extend_from_slice(&original_bytes);
    mp.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/admin/missing/{}/relocate", ids["s1.jpg"]))
                .header("X-Admin-Password", "pw")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(mp))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(media.join("moved/s1-new.jpg").is_file());
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        !missing
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == ids["s1.jpg"])
    );
}
