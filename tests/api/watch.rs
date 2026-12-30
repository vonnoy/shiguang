use crate::common::*;

/// 一起看：创建房间 → 查询公开信息 → 参数校验。
/// （实时状态同步由 service/watch.rs 单测与 Playwright E2E 的真实 WebSocket 覆盖。）
#[tokio::test(flavor = "multi_thread")]
async fn watch_room_create_info_and_validation() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    write_jpeg(&config.media_dir.join("a.jpg"), 64, 64, [10, 20, 30]);
    write_png(&config.media_dir.join("b.png"), 64, 64, [40, 50, 60]);
    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;

    // 创建房间：6 位数字码 + 控制密钥 + 片单快照 + 初始状态
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/watch/rooms",
        &[],
        Some(serde_json::json!({ "source": "auto" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let data = parse_data(&body);
    let code = data["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 6, "房间码应为 6 位数字");
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    assert!(data["control_key"].as_str().unwrap().len() >= 32);
    assert_eq!(data["state"]["index"], 0);
    assert_eq!(data["state"]["playing"], true);
    assert!(data["state"]["server_ts"].as_i64().unwrap() > 0);
    assert_eq!(data["playlist"].as_array().unwrap().len(), 2);
    assert!(data["lan_urls"].is_array());

    // 房间公开信息：状态 + 片单，不泄露控制密钥
    let info = get_json(&app, &format!("/api/watch/rooms/{code}")).await;
    assert_eq!(info["code"], code);
    assert!(info.get("control_key").is_none(), "公开信息不能带控制密钥");
    assert_eq!(info["playlist"].as_array().unwrap().len(), 2);
    assert_eq!(info["connected"], 0);
    assert!(info["server_now"].as_i64().unwrap() > 0);

    // 不存在的房间 → 404
    let missing = if code == "000000" { "000001" } else { "000000" };
    let (status, _, _) = request(&app, "GET", &format!("/api/watch/rooms/{missing}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 非法片单来源 → 400
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/watch/rooms",
        &[],
        Some(serde_json::json!({ "source": "nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 第二个房间拿到不同的房间码
    let (status, _, body2) = send_json(
        &app,
        "POST",
        "/api/watch/rooms",
        &[],
        Some(serde_json::json!({ "source": "auto" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let data2 = parse_data(&body2);
    assert_ne!(data2["code"].as_str().unwrap(), code);
}
