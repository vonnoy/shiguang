use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn hidden_media_is_per_device_admin_groups_restore_and_hard_delete() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    for i in 1..=4u8 {
        write_jpeg(
            &media.join(format!("h{i}.jpg")),
            300,
            200,
            [i * 40, 80, 120],
        );
    }
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;
    let ids = media_ids_by_path(&app).await;
    let (h1, h2, h3, h4) = (ids["h1.jpg"], ids["h2.jpg"], ids["h3.jpg"], ids["h4.jpg"]);
    let auth = [("X-Admin-Password", "pw")];
    let dev_a = [("X-Viewer-Id", "device-aaaa")];
    let dev_b = [("X-Viewer-Id", "device-bbbb")];

    // h1,h2,h3 打成「客厅」合集
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": [h1, h2, h3], "add": [{ "dimension": "location", "value": "客厅" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    async fn feed_count(app: &Router, headers: &[(&str, &str)]) -> usize {
        let (status, _, body) = request(app, "GET", "/api/feed?limit=50", headers).await;
        assert_eq!(status, StatusCode::OK);
        parse_data(&body)["items"].as_array().unwrap().len()
    }
    assert_eq!(feed_count(&app, &dev_a).await, 4);
    assert_eq!(feed_count(&app, &dev_b).await, 4);

    // --- 设备 A 隐藏 h2（原因：不好看）---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_a,
        Some(serde_json::json!({ "media_id": h2, "reason": "ugly" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // A 的流少一张；B 和没带设备标识的请求不受影响
    assert_eq!(feed_count(&app, &dev_a).await, 3);
    assert_eq!(feed_count(&app, &dev_b).await, 4);
    assert_eq!(feed_count(&app, &[]).await, 4);
    // A 的首页今天条目少一张；合集「客厅」A 看到 2 张、B 看到 3 张
    let home_a = {
        let (_, _, body) = request(&app, "GET", "/api/home", &dev_a).await;
        parse_data(&body)
    };
    let today_ids: Vec<i64> = home_a["today"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(today_ids.len(), 3);
    assert!(!today_ids.contains(&h2));
    let living_a = &home_a["collections"][0];
    assert_eq!(living_a["count"], 2);
    assert_ne!(living_a["cover"]["id"].as_i64().unwrap(), h2);
    let home_b = get_json(&app, "/api/home").await;
    assert_eq!(home_b["collections"][0]["count"], 3);
    // 严格隐藏：对隐藏它的设备，详情/缩略图/原文件/预览/下载直链一律 404；
    // 其他设备和后台管理员（Cookie 或口令头）仍可访问（后台预览需要）
    for path in [
        format!("/api/media/{h2}"),
        format!("/api/media/{h2}/thumb"),
        format!("/api/media/{h2}/file"),
        format!("/api/media/{h2}/view"),
    ] {
        let (status, _, _) = request(&app, "GET", &path, &dev_a).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "dev_a 不应能访问 {path}");
        let (status, _, _) = request(&app, "GET", &path, &dev_b).await;
        assert_eq!(status, StatusCode::OK, "dev_b 应能访问 {path}");
        let (status, _, _) = request(&app, "GET", &path, &auth).await;
        assert_eq!(status, StatusCode::OK, "后台应能预览 {path}");
        let (status, _, _) = request(&app, "GET", &path, &[]).await;
        assert_eq!(status, StatusCode::OK, "未带设备标识应能访问 {path}");
    }
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/media/{h2}/prepare"),
        &dev_a,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "隐藏媒体的 prepare 也应 404");

    // --- 参数校验 ---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_a,
        Some(serde_json::json!({ "media_id": h3, "reason": "whatever" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "非法原因应 400");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &[],
        Some(serde_json::json!({ "media_id": h3, "reason": "ugly" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "缺少设备标识应 400");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_a,
        Some(serde_json::json!({ "media_id": 999999, "reason": "ugly" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 设备 A 把 h1 标"重复"、把 h2 改标"重复"；设备 B 把 h3 标"不想让某人看到"
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_a,
        Some(serde_json::json!({ "media_id": h1, "reason": "duplicate" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_a,
        Some(serde_json::json!({ "media_id": h2, "reason": "duplicate" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &dev_b,
        Some(serde_json::json!({ "media_id": h3, "reason": "private" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // A 现在只剩 2 张
    assert_eq!(feed_count(&app, &dev_a).await, 2);
    assert_eq!(feed_count(&app, &dev_b).await, 3);

    // --- 后台：需要口令；按原因分组 ---
    let (status, _, _) = request(&app, "GET", "/api/admin/hidden", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let groups = get_json_auth(&app, "/api/admin/hidden", "pw").await;
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 2, "duplicate 和 private 两组");
    assert_eq!(groups[0]["reason"], "duplicate");
    let dup = groups[0]["items"].as_array().unwrap();
    assert_eq!(dup.len(), 2, "h2 改原因后只保留一条记录");
    let dup_media: Vec<i64> = dup
        .iter()
        .map(|i| i["media"]["id"].as_i64().unwrap())
        .collect();
    assert!(dup_media.contains(&h1) && dup_media.contains(&h2));
    assert!(dup.iter().all(|i| i["viewer_id"] == "device-aaaa"));
    assert_eq!(groups[1]["reason"], "private");
    assert_eq!(groups[1]["items"][0]["viewer_id"], "device-bbbb");
    assert_eq!(groups[1]["items"][0]["media"]["id"].as_i64().unwrap(), h3);

    // --- 恢复：删掉 A 对 h2 的隐藏 ---
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/hidden/device-aaaa/{h2}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(feed_count(&app, &dev_a).await, 3);
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/hidden/device-aaaa/{h2}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // --- 删除：阶段七改为移入回收站（软删可恢复）；彻底删除在回收站里做 ---
    let file_h4 = media.join("h4.jpg");
    let thumb_h4 = state
        .config
        .data_dir
        .join(format!("thumbs/{}/{}.jpg", h4 % 256, h4));
    assert!(file_h4.exists(), "删除前原文件应在");
    assert!(thumb_h4.exists(), "删除前缩略图应在");
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/media/{h4}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!file_h4.exists(), "原文件应移出媒体目录");
    assert!(thumb_h4.exists(), "软删阶段缩略图先保留（恢复时直接用）");
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{h4}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(feed_count(&app, &dev_b).await, 2);
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/media/{h4}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 后台回收站里有这条；彻底删除后缩略图也清掉
    let trash = get_json_auth(&app, "/api/admin/trash", "pw").await;
    assert!(
        trash.as_array().unwrap().iter().any(|t| t["id"] == h4),
        "回收站应包含刚删的媒体: {trash}"
    );
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/trash/{h4}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!thumb_h4.exists(), "彻底删除后缩略图应被清掉");
    // 集合「客厅」不受影响（h4 本来就不在客厅里）
    let home_b = get_json(&app, "/api/home").await;
    assert_eq!(home_b["collections"][0]["count"], 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn auto_collections_generate_pin_ignore_and_respect_hidden() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    // 客厅 2025 年 12 月 4 张；卧室 2025 年 12 月 2 张（不够 3 张不成簇）；事件"旅行" 2025 年 11 月 3 张
    let mk = |name: &str, dt: &str| {
        std::fs::write(media.join(name), jpeg_with_exif(1, dt)).unwrap();
    };
    mk("l1.jpg", "2025:12:01 12:00:00");
    mk("l2.jpg", "2025:12:02 12:00:00");
    mk("l3.jpg", "2025:12:03 12:00:00");
    mk("l4.jpg", "2025:12:04 12:00:00");
    mk("b1.jpg", "2025:12:05 12:00:00");
    mk("b2.jpg", "2025:12:06 12:00:00");
    mk("t1.jpg", "2025:11:10 12:00:00");
    mk("t2.jpg", "2025:11:11 12:00:00");
    mk("t3.jpg", "2025:11:12 12:00:00");

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 9);
    assert_eq!(st.failed, 0);
    let ids = media_ids_by_path(&app).await;
    let auth = [("X-Admin-Password", "pw")];

    let tag = |req: serde_json::Value| {
        let app = app.clone();
        async move {
            let (status, _, _) = send_json(
                &app,
                "POST",
                "/api/admin/media/tags",
                &[("X-Admin-Password", "pw")],
                Some(req),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
    };
    tag(serde_json::json!({ "media_ids": [ids["l1.jpg"], ids["l2.jpg"], ids["l3.jpg"], ids["l4.jpg"]], "add": [{ "dimension": "location", "value": "客厅" }] })).await;
    tag(serde_json::json!({ "media_ids": [ids["b1.jpg"], ids["b2.jpg"]], "add": [{ "dimension": "location", "value": "卧室" }] })).await;
    tag(serde_json::json!({ "media_ids": [ids["t1.jpg"], ids["t2.jpg"], ids["t3.jpg"]], "add": [{ "dimension": "event", "value": "旅行" }] })).await;

    // --- 首页自动合集：客厅 2025 年 12 月（4 张）+ 旅行（3 张）；卧室只有 2 张不出现 ---
    let home = get_json(&app, "/api/home").await;
    let autos = home["auto_collections"].as_array().unwrap();
    assert_eq!(autos.len(), 2);
    let living = autos
        .iter()
        .find(|a| a["label"] == "客厅 · 2025年12月")
        .expect("应生成 客厅 · 2025年12月");
    assert_eq!(living["kind"], "location_month");
    assert_eq!(living["count"], 4);
    assert_eq!(living["pinned"], false);
    assert!(
        living["description"]
            .as_str()
            .unwrap()
            .contains("2025 年 12 月")
    );
    let travel = autos.iter().find(|a| a["label"] == "旅行").unwrap();
    assert_eq!(travel["kind"], "event");
    assert_eq!(travel["count"], 3);
    assert!(
        !autos
            .iter()
            .any(|a| a["label"].as_str().unwrap().contains("卧室"))
    );

    // 详情：新的在前
    let living_id = living["id"].as_i64().unwrap();
    let detail = get_json(&app, &format!("/api/auto-collections/{living_id}")).await;
    let detail_ids: Vec<i64> = detail["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(
        detail_ids,
        vec![ids["l4.jpg"], ids["l3.jpg"], ids["l2.jpg"], ids["l1.jpg"]]
    );
    assert_eq!(detail["count"], 4);
    // 列表接口和首页一致
    let list = get_json(&app, "/api/auto-collections").await;
    assert_eq!(list.as_array().unwrap().len(), 2);

    // --- 设备 A 隐藏 l4：自动合集数量 4→3、封面不再是 l4；设备 B 仍是 4 ---
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/hide",
        &[("X-Viewer-Id", "dev-a")],
        Some(serde_json::json!({ "media_id": ids["l4.jpg"], "reason": "duplicate" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = request(
        &app,
        "GET",
        "/api/auto-collections",
        &[("X-Viewer-Id", "dev-a")],
    )
    .await;
    let autos_a = parse_data(&body);
    let living_a = autos_a
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"].as_i64() == Some(living_id))
        .unwrap();
    assert_eq!(living_a["count"], 3);
    assert_eq!(living_a["cover"]["id"].as_i64().unwrap(), ids["l3.jpg"]);
    let (_, _, body) = request(
        &app,
        "GET",
        &format!("/api/auto-collections/{living_id}"),
        &[("X-Viewer-Id", "dev-a")],
    )
    .await;
    assert_eq!(parse_data(&body)["items"].as_array().unwrap().len(), 3);
    let detail_b = get_json(&app, &format!("/api/auto-collections/{living_id}")).await;
    assert_eq!(detail_b["count"], 4);

    // --- 后台：固定 / 忽略 ---
    let (status, _, _) = request(&app, "GET", "/api/admin/auto-collections", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let admin_list = get_json_auth(&app, "/api/admin/auto-collections", "pw").await;
    let admin_list = admin_list.as_array().unwrap();
    assert_eq!(admin_list.len(), 2);
    let travel_id = travel["id"].as_i64().unwrap();
    // 固定客厅
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/auto-collections/{living_id}/pin"),
        &auth,
        Some(serde_json::json!({ "value": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // 忽略旅行
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/auto-collections/{travel_id}/ignore"),
        &auth,
        Some(serde_json::json!({ "value": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let home = get_json(&app, "/api/home").await;
    let autos = home["auto_collections"].as_array().unwrap();
    assert_eq!(autos.len(), 1, "被忽略的旅行不出现在浏览者面前");
    assert_eq!(autos[0]["label"], "客厅 · 2025年12月");
    assert_eq!(autos[0]["pinned"], true);
    // 被忽略的自动合集详情对浏览者 404
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/auto-collections/{travel_id}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 后台仍能看到被忽略的，并可取消忽略
    let admin_list = get_json_auth(&app, "/api/admin/auto-collections", "pw").await;
    let travel_row = admin_list
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"].as_i64() == Some(travel_id))
        .unwrap();
    assert_eq!(travel_row["ignored"], true);
    assert_eq!(travel_row["pinned"], false);
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/auto-collections/{travel_id}/ignore"),
        &auth,
        Some(serde_json::json!({ "value": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let home = get_json(&app, "/api/home").await;
    assert_eq!(home["auto_collections"].as_array().unwrap().len(), 2);

    // --- 固定的合集在聚类消失后仍保留；取消固定后重算会被清掉 ---
    let untag: Vec<i64> = ["l1.jpg", "l2.jpg", "l3.jpg", "l4.jpg"]
        .iter()
        .map(|k| ids[*k])
        .collect();
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({ "media_ids": untag, "remove": [{ "dimension": "location", "value": "客厅" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let home = get_json(&app, "/api/home").await;
    let autos = home["auto_collections"].as_array().unwrap();
    assert_eq!(autos.len(), 2, "固定住的客厅合集即使标签拆了也还在");
    assert!(autos.iter().any(|a| a["id"].as_i64() == Some(living_id)));
    // 取消固定 → 下次重算删掉它
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/auto-collections/{living_id}/pin"),
        &auth,
        Some(serde_json::json!({ "value": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let home = get_json(&app, "/api/home").await;
    let autos = home["auto_collections"].as_array().unwrap();
    assert_eq!(autos.len(), 1);
    assert_eq!(autos[0]["label"], "旅行");
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/auto-collections/{living_id}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 不存在的 id
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/auto-collections/99999/pin",
        &auth,
        Some(serde_json::json!({ "value": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
