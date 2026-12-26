//! 事件级增量扫描集成测试（不依赖真实 notify：直接调用 ScannerService 的增量入口）。

use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn incremental_scan_handles_add_modify_delete_and_rename() {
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
    assert_eq!(media_ids_by_path(&app).await.len(), 2);

    // 1) 新增：只处理这一条路径，不动其它文件
    write_jpeg(&media.join("c.jpg"), 320, 240, [70, 80, 90]);
    state
        .services
        .scanner
        .ensure_scan_soon_paths(vec![media.join("c.jpg")]);
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 1, "增量扫描只应处理 1 个路径");
    assert_eq!(st.added, 1);
    let ids = media_ids_by_path(&app).await;
    assert!(ids.contains_key("c.jpg"));
    assert_eq!(ids.len(), 3);

    // 2) 修改：大小变化 → 重新入库（Updated），宽高更新
    write_jpeg(&media.join("c.jpg"), 640, 480, [1, 2, 3]);
    state
        .services
        .scanner
        .ensure_scan_soon_paths(vec![media.join("c.jpg")]);
    let st = wait_scan(&state).await;
    assert_eq!(st.updated, 1, "修改后的文件应重新入库：{st:?}");
    let detail = get_json(&app, &format!("/api/media/{}", ids["c.jpg"])).await;
    assert_eq!(detail["width"].as_i64(), Some(640));

    // 3) 删除：记录保留但标记缺失
    std::fs::remove_file(media.join("a.jpg")).unwrap();
    state
        .services
        .scanner
        .ensure_scan_soon_paths(vec![media.join("a.jpg")]);
    let st = wait_scan(&state).await;
    assert_eq!(st.updated, 1, "删除应记为一次更新（标记缺失）：{st:?}");
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    let arr = missing.as_array().unwrap();
    assert_eq!(arr.len(), 1, "{missing}");
    assert_eq!(arr[0]["id"].as_i64(), Some(ids["a.jpg"]));

    // 3b) 文件回来了：清掉缺失标记，不新增记录
    write_jpeg(&media.join("a.jpg"), 200, 150, [10, 20, 30]);
    state
        .services
        .scanner
        .ensure_scan_soon_paths(vec![media.join("a.jpg")]);
    wait_scan(&state).await;
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    assert!(missing.as_array().unwrap().is_empty(), "{missing}");
    assert_eq!(media_ids_by_path(&app).await.len(), 3);

    // 4) 改名 b.jpg → d.jpg：旧路径消失、新路径入库。
    // 两条路径并发处理，结果有两种合理情况：
    // - 新路径先入库、旧路径后标记缺失：added=1, updated=1，旧 id 出现在缺失列表；
    // - 旧路径先标记缺失、新路径按内容哈希自动重新定位：updated=2，沿用原 id（保留标签/帖子关联）。
    std::fs::rename(media.join("b.jpg"), media.join("d.jpg")).unwrap();
    state
        .services
        .scanner
        .ensure_scan_soon_paths(vec![media.join("b.jpg"), media.join("d.jpg")]);
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 2);
    let ids_after = media_ids_by_path(&app).await;
    assert!(ids_after.contains_key("d.jpg"), "新路径应入库");
    let missing = get_json_auth(&app, "/api/admin/missing", "pw").await;
    let old_id_missing = missing
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["id"].as_i64() == Some(ids["b.jpg"]));
    if ids_after["d.jpg"] == ids["b.jpg"] {
        assert_eq!(st.added, 0, "重新定位不应新增记录：{st:?}");
        assert!(
            !old_id_missing,
            "重新定位后旧 id 不应还在缺失列表：{missing}"
        );
    } else {
        assert_eq!(st.added, 1, "新建 + 标记旧路径缺失：{st:?}");
        assert!(old_id_missing, "旧路径应标记缺失：{missing}");
    }

    // 5) 非媒体 / 跳过目录 / 媒体目录之外的路径：全部忽略（total = 0）
    std::fs::write(media.join("notes.txt"), "not media").unwrap();
    state.services.scanner.ensure_scan_soon_paths(vec![
        media.join("notes.txt"),
        media.join("node_modules/x.jpg"),
        tmp.path().join("outside.jpg"),
    ]);
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 0, "不相关路径不应进入增量扫描：{st:?}");
    assert_eq!(st.failed, 0);
}
