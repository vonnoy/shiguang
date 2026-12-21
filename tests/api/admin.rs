use crate::common::*;
use shiguang::config::DeployMode;

#[tokio::test(flavor = "multi_thread")]
async fn cors_is_off_by_default_and_on_when_configured() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);

    // 默认配置：没有 CORS 头
    let state = setup(config.clone()).await;
    let app = router::build_router(state.clone()).unwrap();
    let (_, headers, _) = request(
        &app,
        "GET",
        "/api/health",
        &[("Origin", "http://viewer.example.com")],
    )
    .await;
    assert!(headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());

    // 配置了允许的 Origin：返回对应 CORS 头
    let mut cors_config = config;
    cors_config.cors_allow_origin = Some("http://viewer.example.com".to_string());
    let state2 = AppState::new(Arc::new(cors_config), state.pool.clone());
    let app2 = router::build_router(state2).unwrap();
    let (_, headers, _) = request(
        &app2,
        "GET",
        "/api/health",
        &[("Origin", "http://viewer.example.com")],
    )
    .await;
    assert_eq!(
        headers[header::ACCESS_CONTROL_ALLOW_ORIGIN]
            .to_str()
            .unwrap(),
        "http://viewer.example.com"
    );
    // 允许跨域请求携带 Cookie 会话
    assert_eq!(
        headers[header::ACCESS_CONTROL_ALLOW_CREDENTIALS]
            .to_str()
            .unwrap(),
        "true"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn admin_is_disabled_without_password_and_checks_password() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);

    // --- 没设 SHIGUANG_ADMIN_PASSWORD：整个后台当作不存在 ---
    let state = setup(config.clone()).await;
    let app = router::build_router(state.clone()).unwrap();
    for (method, uri) in [
        ("GET", "/api/admin/session"),
        ("GET", "/api/admin/tags"),
        ("GET", "/api/admin/queue"),
    ] {
        let (status, _, body) = request(&app, method, uri, &[]).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri} 应 404");
        assert!(serde_json::from_slice::<serde_json::Value>(&body).is_ok());
    }
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &[],
        Some(serde_json::json!({ "media_ids": [1], "add": [{ "dimension": "subject", "value": "猫" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 浏览者接口不受影响
    let (status, _, _) = request(&app, "GET", "/api/home", &[]).await;
    assert_eq!(status, StatusCode::OK);

    // --- 设了口令：没带 / 带错 → 401，带对 → 200 ---
    let mut secured = config;
    secured.admin_password = Some("s3cret".to_string());
    let state2 = AppState::new(Arc::new(secured), state.pool.clone());
    let app2 = router::build_router(state2).unwrap();

    let (status, _, _) = request(&app2, "GET", "/api/admin/session", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, body) = request(
        &app2,
        "GET",
        "/api/admin/session",
        &[("X-Admin-Password", "wrong")],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let err: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(err["code"], 40101);
    assert!(err["data"].is_null());
    let (status, _, body) = request(
        &app2,
        "GET",
        "/api/admin/session",
        &[("X-Admin-Password", "s3cret")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["ok"], true);
    let (status, _, _) = request(
        &app2,
        "GET",
        "/api/admin/tags",
        &[("X-Admin-Password", "s3cret")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn intranet_mode_opens_admin_upload_and_scan_without_passwords() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.deploy_mode = DeployMode::Intranet;
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    // 后台免密直接进入，session 返回 open=true
    let (status, _, body) = request(&app, "GET", "/api/admin/session", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let data = parse_data(&body);
    assert_eq!(data["ok"], true);
    assert_eq!(data["open"], true);
    let (status, _, _) = request(&app, "GET", "/api/admin/tags", &[]).await;
    assert_eq!(status, StatusCode::OK);

    // 上传免口令
    let (status, _, body) = request(&app, "GET", "/api/upload/session", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let data = parse_data(&body);
    assert_eq!(data["required"], false);
    assert_eq!(data["authenticated"], true);
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/upload/check",
        &[],
        Some(serde_json::json!({ "hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));

    // 触发扫描不需要登录
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &[], None).await;
    assert!(
        status == StatusCode::OK || status == StatusCode::ACCEPTED,
        "内网模式触发扫描不应 401：{status}"
    );

    // health 反映免密状态
    let health = get_json(&app, "/api/health").await;
    assert_eq!(health["admin_enabled"], true);
    assert_eq!(health["upload_required"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn intranet_mode_keeps_per_device_hidden_filter() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.deploy_mode = DeployMode::Intranet;
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);
    let state = setup(config).await;
    state.services.scanner.try_start();
    let st = wait_scan(&state).await;
    assert_eq!(st.processed, 1);
    let app = router::build_router(state.clone()).unwrap();

    let ids = media_ids_by_path(&app).await;
    let id = ids["a.jpg"];
    let viewer = [("X-Viewer-Id", "device-intranet")];
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &viewer,
        Some(serde_json::json!({ "media_id": id, "reason": "private" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 匿名浏览者（内网免密）不能因为后台开放就把隐藏照片当成后台预览
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{id}"), &viewer).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 没有携带该设备标识的请求（例如后台缩略图 img）仍可访问
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{id}"), &[]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn tagging_creates_collections_with_meta_pinned_and_queue() {
    use chrono::{Days, Local};

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();

    let today = Local::now().date_naive();
    let d1 = today - Days::new(1);
    let d2 = today - Days::new(2);
    let exif_at = |d: chrono::NaiveDate, h: u32| format!("{} {h:02}:00:00", d.format("%Y:%m:%d"));
    // a、b 今天；c 昨天；d、e 前天
    std::fs::write(media.join("a.jpg"), jpeg_with_exif(1, &exif_at(today, 12))).unwrap();
    std::fs::write(media.join("b.jpg"), jpeg_with_exif(1, &exif_at(today, 13))).unwrap();
    std::fs::write(media.join("c.jpg"), jpeg_with_exif(1, &exif_at(d1, 12))).unwrap();
    std::fs::write(media.join("d.jpg"), jpeg_with_exif(1, &exif_at(d2, 12))).unwrap();
    std::fs::write(media.join("e.jpg"), jpeg_with_exif(1, &exif_at(d2, 12))).unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 5);
    assert_eq!(st.failed, 0);

    let ids = media_ids_by_path(&app).await;
    let (a, b, c, d, e) = (
        ids["a.jpg"],
        ids["b.jpg"],
        ids["c.jpg"],
        ids["d.jpg"],
        ids["e.jpg"],
    );
    let auth = [("X-Admin-Password", "pw")];

    // --- 初始待整理队列：3 天，共 5 张，没有标签 ---
    let queue = get_json_auth(&app, "/api/admin/queue", "pw").await;
    let days = queue.as_array().unwrap();
    assert_eq!(days.len(), 3);
    let total_queued: usize = days
        .iter()
        .map(|day| day["items"].as_array().unwrap().len())
        .sum();
    assert_eq!(total_queued, 5);
    assert_eq!(
        days[0]["date"].as_str().unwrap(),
        today.format("%Y-%m-%d").to_string()
    );
    assert_eq!(days[0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(days[0]["items"][0]["tags"].as_array().unwrap().len(), 0);
    assert!(days[0]["items"][0]["thumb_url"].is_string());

    // --- 批量打标：不存在的标签自动创建；默认标为已整理 ---
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [a, b],
            "add": [{ "dimension": "location", "value": "客厅" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let res = parse_data(&body);
    assert_eq!(res["media_count"], 2);
    assert_eq!(res["added"], 2);
    assert_eq!(res["tags"][0]["value"], "客厅");

    // 再给 b、c 打"小猫"
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [b, c],
            "add": [{ "dimension": "subject", "value": "小猫" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // d、e 也打"客厅"（标签已存在，不重复建）
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [d, e],
            "add": [{ "dimension": "location", "value": "客厅" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let res = parse_data(&body);
    assert_eq!(res["added"], 2);

    // --- 参数校验 ---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [a], "add": [{ "dimension": "color", "value": "红" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "非法维度应 400");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [999999], "add": [{ "dimension": "subject", "value": "猫" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "不存在的媒体应 400");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [], "add": [{ "dimension": "subject", "value": "猫" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [a], "add": [{ "dimension": "subject", "value": "   " }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "空标签名应 400");

    // --- 打完标后全部已整理，队列空了 ---
    let queue = get_json_auth(&app, "/api/admin/queue", "pw").await;
    assert_eq!(queue.as_array().unwrap().len(), 0);

    // --- 首页出现两个合集入口：客厅 4 张（最近是今天 b）、小猫 2 张（最近是昨天 c）---
    let home = get_json(&app, "/api/home").await;
    let cols = home["collections"].as_array().unwrap();
    assert_eq!(cols.len(), 2);
    assert_eq!(cols[0]["value"], "客厅");
    assert_eq!(cols[0]["dimension"], "location");
    assert_eq!(cols[0]["count"], 4);
    assert_eq!(cols[0]["description"], "");
    assert_eq!(
        cols[0]["cover"]["id"].as_i64().unwrap(),
        b,
        "没置顶时封面自动取最新一张"
    );
    assert_eq!(cols[1]["value"], "小猫");
    assert_eq!(cols[1]["count"], 2);
    assert_eq!(
        cols[1]["cover"]["id"].as_i64().unwrap(),
        b,
        "小猫里最新的是今天拍 b"
    );

    // --- 合集页详情 + 时间轴分页 ---
    let detail = get_json(&app, &format!("/api/collections/location/{}", enc("客厅"))).await;
    assert_eq!(detail["value"], "客厅");
    assert_eq!(detail["total"], 4);
    assert_eq!(detail["pinned"].as_array().unwrap().len(), 0);
    assert_eq!(detail["cover"]["id"].as_i64().unwrap(), b);

    let page1 = get_json(
        &app,
        &format!("/api/collections/location/{}/media?limit=2", enc("客厅")),
    )
    .await;
    let p1: Vec<i64> = page1["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(p1, vec![b, a], "时间倒序：今天的两张（同秒按 id 倒序）");
    let cursor = page1["next_cursor"].as_str().unwrap();
    let page2 = get_json(
        &app,
        &format!(
            "/api/collections/location/{}/media?limit=2&cursor={cursor}",
            enc("客厅")
        ),
    )
    .await;
    let p2: Vec<i64> = page2["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    // 同一秒拍摄的两张按 id 倒序；并发扫描时 id 分配与文件名顺序无关
    let mut expected_p2 = vec![d, e];
    expected_p2.sort_by(|x, y| y.cmp(x));
    assert_eq!(p2, expected_p2);
    assert!(page2["next_cursor"].is_null());

    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/collections/location/{}", enc("不存在")),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/collections/color/{}", enc("客厅")),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- 编辑合集：简介 + 置顶 ---
    let base = format!("/api/admin/collections/location/{}", enc("客厅"));
    // 没带口令 → 401
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &base,
        &[],
        Some(serde_json::json!({ "description": "x", "pinned_media_ids": [a] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // 置顶了不属于这个合集的媒体 c → 400
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &base,
        &auth,
        Some(serde_json::json!({ "description": "x", "pinned_media_ids": [a, c] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // 超过 3 张 → 400
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &base,
        &auth,
        Some(serde_json::json!({ "description": "x", "pinned_media_ids": [a, b, d, e] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // 简介超过 200 字 → 400
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &base,
        &auth,
        Some(serde_json::json!({ "description": "字".repeat(201), "pinned_media_ids": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 正常保存：简介前后空白被去掉，重复 id 去重，顺序保留
    let (status, _, body) = send_json(
        &app,
        "PUT",
        &base,
        &auth,
        Some(serde_json::json!({ "description": "  我们的客厅  ", "pinned_media_ids": [d, a, d] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let saved = parse_data(&body);
    assert_eq!(saved["description"], "我们的客厅");
    assert_eq!(saved["pinned_ids"], serde_json::json!([d, a]));
    assert_eq!(saved["total"], 4);

    // 浏览者看到的效果：简介、置顶顺序、封面 = 第一张置顶
    let detail = get_json(&app, &format!("/api/collections/location/{}", enc("客厅"))).await;
    assert_eq!(detail["description"], "我们的客厅");
    let pinned: Vec<i64> = detail["pinned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(pinned, vec![d, a]);
    assert_eq!(detail["cover"]["id"].as_i64().unwrap(), d);
    // 首页合集卡片也带上简介和置顶封面
    let home = get_json(&app, "/api/home").await;
    let living = home["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["value"] == "客厅")
        .unwrap();
    assert_eq!(living["description"], "我们的客厅");
    assert_eq!(living["cover"]["id"].as_i64().unwrap(), d);

    // 后台编辑视图回读一致
    let admin_col = get_json_auth(&app, &base, "pw").await;
    assert_eq!(admin_col["pinned_ids"], serde_json::json!([d, a]));
    assert_eq!(admin_col["description"], "我们的客厅");

    // --- 置顶图被移出合集后自动失效（不再显示在置顶里）---
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [d],
            "remove": [{ "dimension": "location", "value": "客厅" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let res = parse_data(&body);
    assert_eq!(res["removed"], 1);
    let detail = get_json(&app, &format!("/api/collections/location/{}", enc("客厅"))).await;
    assert_eq!(detail["total"], 3);
    let pinned: Vec<i64> = detail["pinned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(pinned, vec![a], "d 已不在合集里，置顶自动只剩 a");
    assert_eq!(detail["cover"]["id"].as_i64().unwrap(), a);
    // 取消已整理标记 → b 回到待整理队列，且带着已有的两个标签
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [b], "mark_reviewed": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let queue = get_json_auth(&app, "/api/admin/queue", "pw").await;
    let days = queue.as_array().unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0]["items"].as_array().unwrap().len(), 1);
    assert_eq!(days[0]["items"][0]["id"].as_i64().unwrap(), b);
    let tags: Vec<String> = days[0]["items"][0]["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["value"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(tags, vec!["客厅", "小猫"]);

    // --- 标签管理：列表 + 删除标签（合集随之消失）---
    let all_tags = get_json_auth(&app, "/api/admin/tags", "pw").await;
    let tag_list = all_tags.as_array().unwrap();
    assert_eq!(tag_list.len(), 2);
    let cat_tag = tag_list.iter().find(|t| t["value"] == "小猫").unwrap();
    let cat_id = cat_tag["id"].as_i64().unwrap();
    assert_eq!(cat_tag["count"], 2);
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/tags/{cat_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/collections/subject/{}", enc("小猫")),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "标签删了合集就该没了");
    let (status, _, _) = send_json(&app, "DELETE", "/api/admin/tags/999999", &auth, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // --- 新建标签接口（已存在返回 200，新建立 201）---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/tags",
        &auth,
        Some(serde_json::json!({ "dimension": "location", "value": "客厅" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/tags",
        &auth,
        Some(serde_json::json!({ "dimension": "person", "value": "女朋友" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let created = parse_data(&body);
    assert_eq!(created["value"], "女朋友");
    // 还没打给任何媒体的标签不成为合集
    let home = get_json(&app, "/api/home").await;
    let names: Vec<&str> = home["collections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["value"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["客厅"]);
}
/// 阶段七：归档 / 搜索 / 时间锚点 / TV 片单 / 候选地点与保存 / 回收站恢复彻底删除 / 缺失巡检 / 健康概览。
#[tokio::test(flavor = "multi_thread")]
async fn phase7_archive_search_tv_places_trash_missing_and_health() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    let data_dir = config.data_dir.clone();
    std::fs::write(
        data_dir.join("places.json"),
        r#"{"places":[{"name":"客厅","lat":31.2304,"lon":121.4737,"radius_m":300}]}"#,
    )
    .unwrap();

    let home_lat = [(31, 1), (13, 1), (4944, 100)];
    let home_lon = [(121, 1), (28, 1), (2532, 100)];
    let far_lat = [(31, 1), (18, 1), (0, 1)];
    for (name, dt) in [
        ("g1.jpg", "2025:03:15 10:00:00"),
        ("g2.jpg", "2025:03:15 10:05:00"),
        ("g3.jpg", "2025:03:15 10:10:00"),
    ] {
        std::fs::write(
            media.join(name),
            jpeg_with_exif_gps(dt, home_lat, home_lon, "N", "E"),
        )
        .unwrap();
    }
    std::fs::write(
        media.join("away.jpg"),
        jpeg_with_exif_gps("2025:03:15 11:00:00", far_lat, home_lon, "N", "E"),
    )
    .unwrap();
    std::fs::write(
        media.join("old.jpg"),
        jpeg_with_exif(1, "2024:05:01 09:00:00"),
    )
    .unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    let auth = [("X-Admin-Password", "pw")];
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 5);
    // 扫描完成自动触发自动打标
    let auto = wait_auto_tag(&app, "pw").await;
    assert_eq!(auto["trigger"], "scan");
    assert_eq!(auto["tagged"], 3);

    let ids = media_ids_by_path(&app).await;
    let g1 = ids["g1.jpg"];
    let g2 = ids["g2.jpg"];
    let away = ids["away.jpg"];
    let old = ids["old.jpg"];

    // --- 归档索引 ---
    let archive = get_json(&app, "/api/archive").await;
    let archive = archive.as_array().unwrap();
    assert_eq!(archive[0]["year"], 2025);
    assert_eq!(archive[0]["count"], 4);
    assert!(
        archive[0]["months"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["month"] == "03" && m["count"] == 4)
    );
    assert_eq!(archive[1]["year"], 2024);
    assert_eq!(archive[1]["months"][0]["month"], "05");

    // --- 搜索：合集（含简介）+ 帖子（标题/正文）+ 空查询 ---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [old],
            "add": [{ "dimension": "subject", "value": "小猫" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [old], "title": "小猫的故事", "body": "这是关于小猫的一段回忆" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let post = parse_data(&body);
    let post_id = post["id"].as_i64().unwrap();
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let search = get_json(&app, "/api/search?q=%E5%B0%8F%E7%8C%AB").await; // 小猫
    assert_eq!(search["collections"][0]["value"], "小猫");
    assert_eq!(search["collections"][0]["count"], 1);
    assert_eq!(search["posts"][0]["title"], "小猫的故事");
    // 3 字及以上走 FTS5 trigram（帖子正文/标题 + 标签/合集简介）
    let fts_search = get_json(
        &app,
        "/api/search?q=%E5%B0%8F%E7%8C%AB%E7%9A%84%E6%95%85%E4%BA%8B",
    )
    .await;
    assert_eq!(
        fts_search["posts"][0]["title"], "小猫的故事",
        "{fts_search}"
    );
    // 空查询不报错
    let empty = get_json(&app, "/api/search?q=").await;
    assert!(empty["collections"].as_array().unwrap().is_empty());
    // LIKE 通配符被转义（搜 % 不会匹配全部）
    let pct = get_json(&app, "/api/search?q=%25").await;
    assert!(pct["collections"].as_array().unwrap().is_empty());
    assert!(pct["posts"].as_array().unwrap().is_empty());

    // --- 时间轴时间锚点 ---
    use chrono::TimeZone;
    let end_of_mar15 = chrono::Local
        .with_ymd_and_hms(2025, 3, 15, 23, 59, 59)
        .unwrap()
        .timestamp();
    let feed = get_json(
        &app,
        &format!("/api/feed?anchor_ts={end_of_mar15}&limit=50"),
    )
    .await;
    let feed_ids: Vec<i64> = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["type"] == "media")
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert!(feed_ids.contains(&g1) && feed_ids.contains(&g2) && feed_ids.contains(&away));
    assert!(
        feed_ids.contains(&old),
        "锚点往更旧方向取：2024 年的 old.jpg 应出现在后面"
    );
    assert!(
        !feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["type"] == "post" && i["id"] == post_id),
        "锚点之后（更新）的帖子不应出现"
    );
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/feed?anchor_ts={end_of_mar15}&cursor=m:1:1"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = request(&app, "GET", "/api/feed?anchor_ts=1&cursor=m:1:1", &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- TV 片单 ---
    let tv = get_json(&app, "/api/tv/playlist?source=auto").await;
    assert!(
        !tv["items"].as_array().unwrap().is_empty(),
        "auto 片单应有内容"
    );
    let tv_col = get_json(&app, "/api/tv/playlist?source=collections").await;
    assert!(
        tv_col["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["caption"] == "小猫")
    );
    let (status, _, _) = request(&app, "GET", "/api/tv/playlist?source=bogus", &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- 候选地点 + 保存 places 后自动重算 ---
    let cands = get_json_auth(&app, "/api/admin/places/candidates", "pw").await;
    let cands = cands.as_array().unwrap();
    assert_eq!(cands.len(), 1, "3 张客厅 GPS 应聚成一个候选: {cands:?}");
    assert_eq!(cands[0]["count"], 3);
    assert_eq!(cands[0]["existing_place"], "客厅");
    let lat = cands[0]["lat"].as_f64().unwrap();
    let lon = cands[0]["lon"].as_f64().unwrap();
    let (status, _, body) = send_json(
        &app,
        "PUT",
        "/api/admin/places",
        &auth,
        Some(serde_json::json!({
            "places": [{ "name": "老家", "lat": lat, "lon": lon, "radius_m": 200 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let saved = parse_data(&body);
    assert_eq!(saved["places"][0]["name"], "老家");
    assert_eq!(
        saved["auto_tag_started"], true,
        "保存地点后应自动开始重新打标"
    );
    let auto2 = wait_auto_tag(&app, "pw").await;
    assert_eq!(auto2["processed"], 5, "places 指纹变了 → 全部重新处理");
    let tags = get_json_auth(&app, "/api/admin/tags", "pw").await;
    let tags = tags.as_array().unwrap();
    let hometown = tags
        .iter()
        .find(|t| t["value"] == "老家")
        .expect("应有 老家 标签");
    assert_eq!(hometown["count"], 3);
    assert!(hometown["auto"] == true);
    assert!(
        !tags.iter().any(|t| t["value"] == "客厅"),
        "旧地点自动标签应被清理"
    );
    let cands2 = get_json_auth(&app, "/api/admin/places/candidates", "pw").await;
    assert_eq!(cands2[0]["existing_place"], "老家");
    // PUT 校验失败 → 400
    let (status, _, _) = send_json(
        &app,
        "PUT",
        "/api/admin/places",
        &auth,
        Some(serde_json::json!({ "places": [{ "name": "坏", "lat": 999, "lon": 0 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- 回收站：软删保留关联 → 恢复 → 再删 → 彻底删除 ---
    let g1_path = media.join("g1.jpg");
    let g1_thumb = data_dir.join(format!("thumbs/{}/{}.jpg", g1 % 256, g1));
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/media/{g1}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!g1_path.exists(), "原文件应移到 data/trash");
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{g1}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 隐藏过滤：feed 里不再有它
    let feed = get_json(&app, "/api/feed?limit=50").await;
    assert!(
        !feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["type"] == "media" && i["id"] == g1),
        "软删的媒体不应出现在 feed：{feed}"
    );
    let trash = get_json_auth(&app, "/api/admin/trash", "pw").await;
    let t = trash
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == g1)
        .expect("回收站应有 g1");
    assert_eq!(t["days_left"], 30);
    assert_eq!(t["has_file"], true);
    // 恢复：文件回到原位置、标签关联还在
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/trash/{g1}/restore"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(g1_path.exists(), "恢复后原文件应回到媒体目录");
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{g1}"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    let col = get_json(
        &app,
        &format!("/api/collections/location/{}/media?limit=50", enc("老家")),
    )
    .await;
    assert!(
        col["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == g1),
        "恢复后标签关联应保留"
    );
    // 再删 → 彻底删除
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/media/{g1}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/trash/{g1}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!g1_thumb.exists(), "彻底删除后缩略图应清掉");
    let trash = get_json_auth(&app, "/api/admin/trash", "pw").await;
    assert!(!trash.as_array().unwrap().iter().any(|t| t["id"] == g1));
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/trash/{g1}/restore"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // --- 缺失文件巡检：磁盘上删一张，重新扫描 → 打上 missing；放回来再扫描 → 清掉 ---
    let g2_path = media.join("g2.jpg");
    let g2_bytes = std::fs::read(&g2_path).unwrap();
    std::fs::remove_file(&g2_path).unwrap();
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    assert!(status == StatusCode::ACCEPTED || status == StatusCode::OK);
    let _ = wait_scan(&state).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        missing.as_array().unwrap().iter().any(|m| m["id"] == g2),
        "应检出缺失: {missing}"
    );
    let health = get_json_auth(&app, "/api/admin/health", "pw").await;
    assert_eq!(health["missing"], 1);
    assert_eq!(health["places_count"], 1);
    assert!(health["data_dir_bytes"].as_u64().unwrap() > 0);
    assert_eq!(health["trash_days"], 30);
    // 文件放回来 → 巡检标记清掉
    std::fs::write(&g2_path, g2_bytes).unwrap();
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    assert!(status == StatusCode::ACCEPTED || status == StatusCode::OK);
    let _ = wait_scan(&state).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(
        missing.as_array().unwrap().is_empty(),
        "文件回来后缺失标记应清掉: {missing}"
    );

    // 缺失文件「移除记录」
    std::fs::remove_file(&g2_path).unwrap();
    let (status, _, _) = send_json(&app, "POST", "/api/scan", &auth, None).await;
    assert!(status == StatusCode::ACCEPTED || status == StatusCode::OK);
    let _ = wait_scan(&state).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/missing/{g2}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(missing.as_array().unwrap().is_empty());
    // 权限边界：新接口不带口令 → 401
    for (method, path) in [
        ("GET", "/api/admin/health"),
        ("GET", "/api/admin/trash"),
        ("GET", "/api/admin/places/candidates"),
        ("POST", "/api/admin/auto-tag/clear"),
    ] {
        let (status, _, _) = request(&app, method, path, &[]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cross_site_writes_are_rejected_but_same_origin_and_clients_work() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("adminpw123".to_string());
    config.deploy_mode = DeployMode::Intranet; // 内网免密：CSRF 防护尤其重要
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);
    let state = setup(config).await;
    let app = router::build_router(state).unwrap();

    // 跨站来源：写接口 403 + 统一信封 40301
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/login",
        &[
            ("Origin", "http://evil.example"),
            ("Host", "127.0.0.1:8787"),
        ],
        Some(serde_json::json!({ "password": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let err: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(err["code"], 40301);

    // Sec-Fetch-Site: cross-site 同样拒绝
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/upload/check",
        &[("Sec-Fetch-Site", "cross-site")],
        Some(serde_json::json!({ "hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 同源写请求放行（内网模式 /api/admin/login 直接 ok）
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/login",
        &[
            ("Host", "192.168.1.10:8787"),
            ("Origin", "http://192.168.1.10:8787"),
        ],
        Some(serde_json::json!({ "password": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 非浏览器客户端（无 Origin / Sec-Fetch-Site）保持兼容
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/upload/check",
        &[],
        Some(serde_json::json!({ "hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 读接口不受来源限制
    let (status, _, _) = request(
        &app,
        "GET",
        "/api/home",
        &[("Origin", "http://evil.example")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn trusted_proxy_enables_forwarded_https_and_secure_cookie() {
    use axum::extract::ConnectInfo;
    use std::net::SocketAddr;

    async fn post_login(
        app: &Router,
        peer: &str,
        headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = Request::builder()
            .method("POST")
            .uri("/api/admin/login")
            .header(header::CONTENT_TYPE, "application/json");
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let mut req = builder
            .body(Body::from(
                serde_json::json!({ "password": "adminpw123" }).to_string(),
            ))
            .unwrap();
        let addr: SocketAddr = peer.parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(addr));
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

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("adminpw123".to_string());
    config.trusted_proxies = shiguang::client_ip::TrustedProxies::parse("127.0.0.1").unwrap();
    let state = setup(config.clone()).await;
    let app = router::build_router(state).unwrap();

    // 可信代理 127.0.0.1 + X-Forwarded-Proto: https → Secure Cookie + HSTS
    let (status, hdrs, _) = post_login(
        &app,
        "127.0.0.1:50000",
        &[
            ("Host", "photos.example.com"),
            ("Origin", "https://photos.example.com"),
            ("X-Forwarded-Proto", "https"),
            ("X-Forwarded-For", "203.0.113.9"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = hdrs.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(
        cookie.contains("Secure"),
        "经可信代理 HTTPS 应加 Secure：{cookie}"
    );
    assert_eq!(
        hdrs.get(header::STRICT_TRANSPORT_SECURITY)
            .unwrap()
            .to_str()
            .unwrap(),
        "max-age=31536000; includeSubDomains"
    );

    // 不可信直连对端伪造 X-Forwarded-Proto: https → 不加 Secure / HSTS
    let (status, hdrs, _) = post_login(
        &app,
        "198.51.100.7:50000",
        &[
            ("Host", "203.0.113.10:8787"),
            ("Origin", "http://203.0.113.10:8787"),
            ("X-Forwarded-Proto", "https"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = hdrs.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(
        !cookie.contains("Secure"),
        "不可信来源不应采信转发头：{cookie}"
    );
    assert!(hdrs.get(header::STRICT_TRANSPORT_SECURITY).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn viewer_password_gate_protects_browsing_apis_only_when_configured() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("adminpw123".to_string());
    config.viewer_password = Some("viewerpw1".to_string());
    let media = config.media_dir.clone();
    write_jpeg(&media.join("a.jpg"), 64, 64, [1, 2, 3]);
    let state = setup(config.clone()).await;
    state.services.scanner.try_start();
    wait_scan(&state).await;
    let app = router::build_router(state.clone()).unwrap();

    // 未登录：浏览接口 401；health / viewer 会话 / 独立口令后台不受影响
    let (status, _, body) = request(&app, "GET", "/api/home", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let err: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(err["code"], 40101);
    let id: i64 = sqlx::query_scalar("SELECT id FROM media LIMIT 1")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{id}/thumb"), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let health = get_json(&app, "/api/health").await;
    assert_eq!(health["viewer_required"], true);
    let s = get_json(&app, "/api/viewer/session").await;
    assert_eq!(s["required"], true);
    assert_eq!(s["authenticated"], false);

    // 后台口令与上传口令各自独立：admin 接口带后台口令仍可用
    let (status, _, _) = request(
        &app,
        "GET",
        "/api/admin/session",
        &[("X-Admin-Password", "adminpw123")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 访客口令登录错误 → 401；正确 → Set-Cookie 会话 cookie 可访问浏览接口
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/viewer/login",
        &[],
        Some(serde_json::json!({ "password": "wrongpw1" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, hdrs, _) = send_json(
        &app,
        "POST",
        "/api/viewer/login",
        &[],
        Some(serde_json::json!({ "password": "viewerpw1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = hdrs
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert!(cookie.starts_with("sg_viewer_session="), "{cookie}");
    let authed = [("Cookie", cookie.as_str())];
    let (status, _, _) = request(&app, "GET", "/api/home", &authed).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{id}/thumb"), &authed).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = request(&app, "GET", "/api/viewer/session", &authed).await;
    let s = parse_data(&body);
    assert_eq!(s["authenticated"], true);

    // 退出后失效
    let (status, _, _) = send_json(&app, "POST", "/api/viewer/logout", &authed, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = request(&app, "GET", "/api/home", &authed).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 内网模式忽略访客口令
    let mut lan = config;
    lan.deploy_mode = DeployMode::Intranet;
    let lan_state = AppState::new(Arc::new(lan), state.pool.clone());
    let lan_app = router::build_router(lan_state).unwrap();
    let (status, _, _) = request(&lan_app, "GET", "/api/home", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let health = get_json(&lan_app, "/api/health").await;
    assert_eq!(health["viewer_required"], false);
}
