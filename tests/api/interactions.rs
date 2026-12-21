use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn interactions_comments_reactions_and_family_picks() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("social.jpg"), 320, 240, [80, 120, 200]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let mid = ids["social.jpg"];
    let auth = [("X-Admin-Password", "pw")];
    let dev = [("X-Viewer-Id", "family-device-1")];

    // 建一篇已发布帖子
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [mid], "title": "家庭帖子", "body": "周末" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let post_id = parse_data(&body)["id"].as_i64().unwrap();
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 评论
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/post/{post_id}/comments"),
        &[],
        Some(serde_json::json!({ "author": "妈妈", "body": "真好看" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(parse_data(&body)["author"], "妈妈");
    // 空评论 400
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/post/{post_id}/comments"),
        &[],
        Some(serde_json::json!({ "body": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 回应：需要设备标识；可切换
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{mid}/reactions"),
        &[],
        Some(serde_json::json!({ "emoji": "❤️" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{mid}/reactions"),
        &dev,
        Some(serde_json::json!({ "emoji": "❤️" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let s = parse_data(&body);
    assert_eq!(s["reactions"][0]["emoji"], "❤️");
    assert_eq!(s["reactions"][0]["count"], 1);
    assert_eq!(s["my_reactions"][0], "❤️");
    // 重复点击取消
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{mid}/reactions"),
        &dev,
        Some(serde_json::json!({ "emoji": "❤️" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        parse_data(&body)["reactions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // 不支持表情 400
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{mid}/reactions"),
        &dev,
        Some(serde_json::json!({ "emoji": "💩" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 汇总
    let (status, _, body) = request(
        &app,
        "GET",
        &format!("/api/interactions/post/{post_id}"),
        &dev,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let summary = parse_data(&body);
    assert_eq!(summary["comments"].as_array().unwrap().len(), 1);
    assert_eq!(summary["comments"][0]["body"], "真好看");
    // 不存在的目标 / 非法类型
    let (status, _, _) = request(&app, "GET", "/api/interactions/post/999999", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = request(&app, "GET", "/api/interactions/other/1", &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 家庭片单
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/family/picks/{mid}"),
        &dev,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let res = parse_data(&body);
    assert_eq!(res["picked"], true);
    assert_eq!(res["count"], 1);
    let (status, _, body) = request(&app, "GET", "/api/family/picks", &dev).await;
    assert_eq!(status, StatusCode::OK);
    let picks = parse_data(&body);
    assert_eq!(picks.as_array().unwrap().len(), 1);
    assert_eq!(picks[0]["id"], mid);
    assert_eq!(picks[0]["added_by"], "family-device-1");
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/family/picks/{mid}"),
        &dev,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["picked"], false);
    let (status, _, body) = request(&app, "GET", "/api/family/picks", &dev).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse_data(&body).as_array().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_filter_posts_interactions_picks_scan_auth_and_health_paths() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 320, 240, [200, 40, 40]);
    write_jpeg(&media.join("b.jpg"), 320, 240, [40, 200, 40]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let (a, b) = (ids["a.jpg"], ids["b.jpg"]);
    let auth = [("X-Admin-Password", "pw")];
    let dev = [("X-Viewer-Id", "device-hidden-1")];
    let other = [("X-Viewer-Id", "device-other-2")];

    // 帖子含两张图并发布
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [a, b], "title": "两图帖子", "body": "正文" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let post_id = parse_data(&body)["id"].as_i64().unwrap();
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = request(&app, "GET", &format!("/api/posts/{post_id}"), &other).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["media"].as_array().unwrap().len(), 2);

    // 该设备隐藏 b
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev,
        Some(serde_json::json!({ "media_id": b, "reason": "private" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 帖子详情 / 混合流帖子卡片都剔除被隐藏的 b
    let (status, _, body) = request(&app, "GET", &format!("/api/posts/{post_id}"), &dev).await;
    assert_eq!(status, StatusCode::OK);
    let detail = parse_data(&body);
    assert_eq!(detail["media"].as_array().unwrap().len(), 1);
    assert_eq!(detail["media"][0]["id"], a);
    let (status, _, body) = request(&app, "GET", "/api/feed?limit=50", &dev).await;
    assert_eq!(status, StatusCode::OK);
    let feed = parse_data(&body);
    let card = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["type"] == "post" && it["id"] == post_id)
        .expect("帖子应出现在混合流");
    assert_eq!(card["media_count"], 1);
    assert_eq!(card["cover"]["id"], a);

    // 隐藏媒体的互动接口返回 404；评论也不能发
    let (status, _, _) = request(&app, "GET", &format!("/api/interactions/media/{b}"), &dev).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{b}/comments"),
        &dev,
        Some(serde_json::json!({ "body": "看不见的评论" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) =
        request(&app, "GET", &format!("/api/interactions/media/{b}"), &other).await;
    assert_eq!(status, StatusCode::OK);

    // 片单：隐藏媒体不能收藏；已收藏的隐藏媒体在列表里过滤掉
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/family/picks/{b}"),
        &other,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = request(&app, "GET", "/api/family/picks", &dev).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse_data(&body).as_array().unwrap().is_empty());
    let (status, _, _) =
        send_json(&app, "POST", &format!("/api/family/picks/{b}"), &dev, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 触发扫描：配置了口令后匿名请求被拒绝，管理员口令可触发
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &[], None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    assert!(status == StatusCode::ACCEPTED || status == StatusCode::OK);
    wait_scan(&state).await;

    // /api/health 目录路径只对管理员暴露
    let (status, _, body) = request(&app, "GET", "/api/health", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let public_health = parse_data(&body);
    assert!(public_health.get("media_dir").is_none());
    assert!(public_health.get("data_dir").is_none());
    let (status, _, body) = request(&app, "GET", "/api/health", &auth).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse_data(&body)["media_dir"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn family_activity_and_undo_hide() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("act-a.jpg"), 320, 240, [180, 90, 40]);
    write_jpeg(&media.join("act-b.jpg"), 320, 240, [40, 160, 90]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let (a, b) = (ids["act-a.jpg"], ids["act-b.jpg"]);
    let auth = [("X-Admin-Password", "pw")];
    let dev = [("X-Viewer-Id", "device-activity-1")];
    let other = [("X-Viewer-Id", "device-activity-2")];

    // 帖子 + 评论
    let (_, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [a], "title": "周末", "body": "一起去公园" })),
    )
    .await;
    let post_id = parse_data(&body)["id"].as_i64().unwrap();
    send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    send_json(
        &app,
        "POST",
        &format!("/api/interactions/post/{post_id}/comments"),
        &dev,
        Some(serde_json::json!({ "author": "爸爸", "body": "真不错" })),
    )
    .await;
    // 对 b 回应并加入片单
    send_json(
        &app,
        "POST",
        &format!("/api/interactions/media/{b}/reactions"),
        &dev,
        Some(serde_json::json!({ "emoji": "❤️" })),
    )
    .await;
    send_json(&app, "POST", &format!("/api/family/picks/{b}"), &dev, None).await;

    let (status, _, body) = request(&app, "GET", "/api/family/activity", &dev).await;
    assert_eq!(status, StatusCode::OK);
    let items = parse_data(&body)["items"].as_array().unwrap().clone();
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "comment" && i["body"] == "真不错")
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "reaction" && i["emoji"] == "❤️")
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "pick" && i["media_id"] == b)
    );

    // 隐藏 b 后，该设备的动态里不再出现关于 b 的条目
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev,
        Some(serde_json::json!({ "media_id": b, "reason": "private" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = request(&app, "GET", "/api/family/activity", &dev).await;
    let items = parse_data(&body)["items"].as_array().unwrap().clone();
    assert!(
        !items
            .iter()
            .any(|i| i["target_type"] == "media" && i["target_id"] == b),
        "{items:?}"
    );
    let (_, _, body) = request(&app, "GET", "/api/family/activity", &other).await;
    let items = parse_data(&body)["items"].as_array().unwrap().clone();
    assert!(
        items
            .iter()
            .any(|i| i["target_type"] == "media" && i["target_id"] == b)
    );

    // 撤销隐藏（undo）：b 重新出现在该设备的时间轴和动态里
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide/restore",
        &dev,
        Some(serde_json::json!({ "media_id": b })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = request(&app, "GET", "/api/media?limit=50", &dev).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        parse_data(&body)["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == b)
    );
    let (_, _, body) = request(&app, "GET", "/api/family/activity", &dev).await;
    let items = parse_data(&body)["items"].as_array().unwrap().clone();
    assert!(
        items
            .iter()
            .any(|i| i["target_type"] == "media" && i["target_id"] == b)
    );
}
