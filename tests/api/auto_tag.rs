use crate::common::*;

/// 阶段六：自动打标端到端验证。
/// 覆盖：EXIF GPS 解析（含老数据补读 gps_checked=0）→ places.json 最近地点匹配 → 自动 location 标签；
/// 同天同地点 ≥3 张 → 自动 event 标签 → 自动合集；重复运行不重复打标（断点签名）；
/// 标签合并（关联迁移 + 冲突去重 + collection_meta 迁移）；places.json 变化后重算并清理失效自动标签。
#[tokio::test(flavor = "multi_thread")]
async fn auto_tagging_gps_events_relabel_and_tag_merge() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();
    let data_dir = config.data_dir.clone();

    // 地点映射表：客厅在 (31.2304, 121.4737) 半径 300 米；公园很远
    std::fs::write(
        data_dir.join("places.json"),
        r#"{"places":[
            {"name":"客厅","lat":31.2304,"lon":121.4737,"radius_m":300},
            {"name":"公园","lat":39.9,"lon":116.4,"radius_m":100}
        ]}"#,
    )
    .unwrap();

    // 离客厅约 0~1 米的 DMS（31°13'49.44" N, 121°28'25.32" E ≈ 31.2304, 121.4737）
    let home_lat = [(31, 1), (13, 1), (4944, 100)];
    let home_lon = [(121, 1), (28, 1), (2532, 100)];
    // 约 7.7 km 外（半径外）
    let far_lat = [(31, 1), (18, 1), (0, 1)];

    for (name, dt) in [
        ("home1.jpg", "2025:03:15 10:00:00"),
        ("home2.jpg", "2025:03:15 10:05:00"),
        ("home3.jpg", "2025:03:15 10:10:00"),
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

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    let auth = [("X-Admin-Password", "pw")];

    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 4);
    assert_eq!(st.added, 4);

    // 阶段七：扫描完成后自动衔接自动打标（不用手动点按钮）
    let auto1 = wait_auto_tag(&app, "pw").await;
    assert_eq!(auto1["trigger"], "scan");
    assert_eq!(auto1["processed"], 4);
    assert_eq!(auto1["tagged"], 3);
    assert_eq!(auto1["events"], 1);

    // 清掉这次自动成果、重置 GPS 标记，继续验证阶段六的手动流程 / 合并 / 重算
    let (status, _, _) = send_json(&app, "POST", "/api/admin/auto-tag/clear", &auth, None).await;
    assert_eq!(status, StatusCode::OK);
    // 模拟阶段六之前入库的老数据：GPS 列还没读过 → 自动打标任务应补读 EXIF
    sqlx::query("UPDATE media SET gps_checked = 0, gps_lat = NULL, gps_lon = NULL")
        .execute(&state.pool)
        .await
        .unwrap();

    let ids = media_ids_by_path(&app).await;
    let home1 = ids["home1.jpg"];
    let home2 = ids["home2.jpg"];
    let home3 = ids["home3.jpg"];
    let away = ids["away.jpg"];

    // 手动给 away + home1 打上一个近义地点标签"起居室"，并写一句合集简介（等会合并进"客厅"）
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/media/tags",
        &auth,
        Some(serde_json::json!({
            "media_ids": [away, home1],
            "add": [{ "dimension": "location", "value": "起居室" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/collections/location/{}", enc("起居室")),
        &auth,
        Some(serde_json::json!({ "description": "老叫法", "pinned_media_ids": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // --- 启动自动打标 ---
    let (status, _, _) = request(&app, "GET", "/api/admin/auto-tag", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "后台接口要口令");
    let (status, _, body) = send_json(&app, "POST", "/api/admin/auto-tag", &auth, None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "首次启动应返回 202");
    let start = parse_data(&body);
    assert_eq!(start["started"], true);
    let overview = wait_auto_tag(&app, "pw").await;
    assert_eq!(overview["total"], 4);
    assert_eq!(overview["processed"], 4);
    assert_eq!(overview["tagged"], 3, "home1~3 各新增一个 客厅 地点标签");
    assert_eq!(overview["events"], 1, "同天同地点 3 张 → 1 个事件簇");
    assert_eq!(overview["failed"], 0);
    assert!(
        overview["last_error"].is_null(),
        "last_error={}",
        overview["last_error"]
    );
    assert_eq!(overview["places"].as_array().unwrap().len(), 2);
    assert!(
        overview["places_file"]
            .as_str()
            .unwrap()
            .ends_with("places.json")
    );

    // 标签：客厅(3, auto) / 起居室(2, 手动) / 事件 客厅 · 2025年3月15日(3, auto)
    let tags = get_json_auth(&app, "/api/admin/tags", "pw").await;
    let tags = tags.as_array().unwrap();
    let find_tag = |dim: &str, value: &str| -> serde_json::Value {
        tags.iter()
            .find(|t| t["dimension"] == dim && t["value"] == value)
            .unwrap_or_else(|| panic!("缺标签 {dim}/{value}: {tags:?}"))
            .clone()
    };
    let living = find_tag("location", "客厅");
    assert_eq!(living["count"], 3);
    assert_eq!(living["auto"], true);
    let old_name = find_tag("location", "起居室");
    assert_eq!(old_name["count"], 2);
    assert_eq!(old_name["auto"], false);
    let event = find_tag("event", "客厅 · 2025年3月15日");
    assert_eq!(event["count"], 3);
    assert_eq!(event["auto"], true);

    // 数据库里 GPS 已补读并写回
    let gps: (Option<f64>, Option<f64>, i64) =
        sqlx::query_as("SELECT gps_lat, gps_lon, gps_checked FROM media WHERE id = ?")
            .bind(home1)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(gps.2, 1);
    assert!((gps.0.unwrap() - 31.2304).abs() < 1e-3);
    assert!((gps.1.unwrap() - 121.4737).abs() < 1e-3);
    let away_gps: (Option<f64>, i64) =
        sqlx::query_as("SELECT gps_lat, gps_checked FROM media WHERE id = ?")
            .bind(away)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(away_gps.1, 1);
    assert!(away_gps.0.is_some());

    // 自动合集：条件两处复用自动合集机制
    // - 事件簇：event 标签 客厅 · 2025年3月15日（3 张）
    // - 同月同地点：location 标签 客厅 + 2025 年 3 月（3 张）
    let autos = get_json(&app, "/api/auto-collections").await;
    let autos = autos.as_array().unwrap();
    let auto_labels: Vec<&str> = autos.iter().map(|a| a["label"].as_str().unwrap()).collect();
    assert!(
        auto_labels.contains(&"客厅 · 2025年3月15日"),
        "{auto_labels:?}"
    );
    assert!(auto_labels.contains(&"客厅 · 2025年3月"), "{auto_labels:?}");
    let event_auto = autos
        .iter()
        .find(|a| a["label"] == "客厅 · 2025年3月15日")
        .unwrap();
    assert_eq!(event_auto["kind"], "event");
    assert_eq!(event_auto["count"], 3);

    // --- 再跑一次：全部跳过，不重复打标 ---
    let (status, _, _) = send_json(&app, "POST", "/api/admin/auto-tag", &auth, None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let overview = wait_auto_tag(&app, "pw").await;
    assert_eq!(overview["total"], 0);
    assert_eq!(overview["processed"], 0);
    assert_eq!(overview["tagged"], 0);
    assert_eq!(overview["skipped"], 4);
    assert_eq!(overview["events"], 1);
    let tags_again = get_json_auth(&app, "/api/admin/tags", "pw").await;
    assert_eq!(
        tags_again.as_array().unwrap().len(),
        tags.len(),
        "幂等：不新增重复标签"
    );

    // --- 标签合并：起居室 → 客厅 ---
    let living_id = living["id"].as_i64().unwrap();
    let old_id = old_name["id"].as_i64().unwrap();
    let event_id = event["id"].as_i64().unwrap();

    // 参数校验
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/tags/merge",
        &auth,
        Some(serde_json::json!({ "from_id": living_id, "into_id": living_id })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "不能合并到自己");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/tags/merge",
        &auth,
        Some(serde_json::json!({ "from_id": old_id, "into_id": event_id })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "不同维度不能合并");
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/tags/merge",
        &auth,
        Some(serde_json::json!({ "from_id": old_id, "into_id": 999999 })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/tags/merge",
        &auth,
        Some(serde_json::json!({ "from_id": old_id, "into_id": living_id })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let merged = parse_data(&body);
    assert_eq!(merged["moved"], 1, "away.jpg 的关联迁入");
    assert_eq!(merged["deduped"], 1, "home1 两张标签都有 → 去重");
    assert_eq!(merged["into"]["value"], "客厅");

    let tags = get_json_auth(&app, "/api/admin/tags", "pw").await;
    let tags = tags.as_array().unwrap();
    assert!(
        !tags.iter().any(|t| t["value"] == "起居室"),
        "源标签应被删除"
    );
    let living_after = tags
        .iter()
        .find(|t| t["dimension"] == "location" && t["value"] == "客厅")
        .unwrap();
    assert_eq!(living_after["count"], 4, "3 张自动 + away 手动迁入");

    // collection_meta 跟着迁到客厅
    let admin_col = get_json_auth(
        &app,
        &format!("/api/admin/collections/location/{}", enc("客厅")),
        "pw",
    )
    .await;
    assert_eq!(admin_col["description"], "老叫法");
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/admin/collections/location/{}", enc("起居室")),
        &auth,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 浏览者合集里 客厅 现在有 4 张，away 也在里面
    let col_media = get_json(
        &app,
        &format!("/api/collections/location/{}/media?limit=50", enc("客厅")),
    )
    .await;
    let col_ids: Vec<i64> = col_media["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(col_ids.len(), 4);
    assert!(col_ids.contains(&away));
    assert!(col_ids.contains(&home2) && col_ids.contains(&home3));

    // --- 地点映射表变化：删掉客厅 → 重新打标时自动关联撤销、事件标签清空删除 ---
    // 注意此时 home1 和 away 的"客厅"关联是手动/合并来的（manual），home2/home3 仍是 auto；
    // 重算后 home2/home3 的 auto 关联被撤掉，客厅剩 2 张（house1 + away）→ 事件簇不足 3 张。
    std::fs::write(data_dir.join("places.json"), r#"{"places":[]}"#).unwrap();
    let (status, _, _) = send_json(&app, "POST", "/api/admin/auto-tag", &auth, None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let overview = wait_auto_tag(&app, "pw").await;
    assert_eq!(overview["total"], 4, "映射表指纹变了 → 重新处理全部媒体");
    assert_eq!(overview["processed"], 4);
    assert_eq!(overview["tagged"], 0, "没有新地点可打");
    assert_eq!(overview["events"], 0);

    let tags = get_json_auth(&app, "/api/admin/tags", "pw").await;
    let tags = tags.as_array().unwrap();
    assert!(
        !tags.iter().any(|t| t["value"] == "客厅 · 2025年3月15日"),
        "事件簇不再成立 → 自动事件标签被清理: {tags:?}"
    );
    let living_after = tags
        .iter()
        .find(|t| t["dimension"] == "location" && t["value"] == "客厅")
        .unwrap();
    assert_eq!(living_after["count"], 2, "只剩手动/合并来的 home1 + away");
    let queue = get_json_auth(&app, "/api/admin/queue?days=30", "pw").await;
    let all_queue_ids: Vec<i64> = queue
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| d["items"].as_array().unwrap().iter())
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    // home2/home3 从未手动整理过 → 仍在待整理队列里，且自动标签已撤销
    assert!(all_queue_ids.contains(&home2) && all_queue_ids.contains(&home3));
    let home2_item = queue
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| d["items"].as_array().unwrap().iter())
        .find(|i| i["id"] == home2)
        .unwrap();
    assert_eq!(home2_item["tags"].as_array().unwrap().len(), 0);
}
