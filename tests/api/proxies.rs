use crate::common::*;

/// 阶段七：HEIC 转 JPEG 代理、HEVC MOV 转 H.264 MP4 代理、Live Photo 配对与排除。
#[tokio::test(flavor = "multi_thread")]
async fn phase7_proxy_heic_hevc_and_live_photo_pairing() {
    let Some((ffmpeg, ffprobe)) = ffmpeg_tools() else {
        eprintln!("跳过：没有 tools/ffmpeg");
        return;
    };
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.ffmpeg = Some(ffmpeg.clone());
    config.ffprobe = Some(ffprobe.clone());
    let media = config.media_dir.clone();
    let data_dir = config.data_dir.clone();

    // 合成 HEIC 照片 + 同名 2 秒 HEVC MOV（Live Photo）+ 普通 JPEG
    let heic = media.join("IMG_0001.heic");
    run_ffmpeg(
        &ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=160x120",
            "-frames:v",
            "1",
            "-c:v",
            "libx265",
            "-x265-params",
            "log-level=error",
            "-f",
            "image2",
            heic.to_str().unwrap(),
        ],
    );
    let mov = media.join("IMG_0001.MOV");
    run_ffmpeg(
        &ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x120:d=2",
            "-c:v",
            "libx265",
            "-x265-params",
            "log-level=error",
            "-tag:v",
            "hvc1",
            "-an",
            "-f",
            "mov",
            mov.to_str().unwrap(),
        ],
    );
    write_jpeg(&media.join("plain.jpg"), 320, 240, [20, 160, 80]);

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 3, "HEIC + MOV + JPG");
    assert_eq!(
        st.failed, 0,
        "三种都应入库成功（HEIC 靠 ffmpeg 缩略图/ffprobe 宽高）"
    );
    assert_eq!(st.added, 3);

    // Live Photo：MOV 被配对，不出现在时间轴列表里
    let ids = media_ids_by_path(&app).await;
    assert!(ids.contains_key("IMG_0001.heic"));
    assert!(ids.contains_key("plain.jpg"));
    assert!(
        !ids.contains_key("IMG_0001.MOV"),
        "伴生视频不应出现在 /api/media 列表"
    );
    let heic_id = ids["IMG_0001.heic"];
    let plain_id = ids["plain.jpg"];
    let detail = get_json(&app, &format!("/api/media/{heic_id}")).await;
    assert_eq!(
        detail["view_state"], "pending",
        "HEIC 需要代理，还没生成时是 pending"
    );
    assert!(
        detail["view_url"].as_str().unwrap().contains("pv=3"),
        "需要代理的 view_url 应带代理方案版本（避免命中旧代理缓存）: {detail}"
    );
    assert!(
        detail["width"].is_number() && detail["height"].is_number(),
        "HEIC 宽高由 ffprobe 兜底: {detail}"
    );
    assert!(
        detail["thumb_url"].is_string(),
        "HEIC 缩略图应由 ffmpeg 生成"
    );
    let live = &detail["live_video"];
    assert!(
        live.is_object(),
        "HEIC 详情应带 Live Photo 伴生视频: {detail}"
    );
    let live_id = live["id"].as_i64().unwrap();
    assert_eq!(live["view_state"], "pending", "HEVC MOV 需要转码代理");

    // 未就绪时 /view 返回 202
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{heic_id}/view"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // 普通 JPEG 不需要代理，直接 200 返回原图
    let (status, headers, body) =
        request(&app, "GET", &format!("/api/media/{plain_id}/view"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(&body[..2], &[0xFF, 0xD8]);

    // 等 HEIC 代理就绪 → /view 返回 JPEG（且落在 data/proxies 下）
    wait_proxy_ready(&app, heic_id).await;
    let (status, headers, body) =
        request(&app, "GET", &format!("/api/media/{heic_id}/view"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(&body[..2], &[0xFF, 0xD8], "/view 应返回 JPEG 代理");
    assert!(
        data_dir
            .join(format!("proxies/{}/{}.jpg", heic_id % 256, heic_id))
            .is_file()
    );

    // 等伴生 MOV 代理就绪 → /view 返回 MP4（H.264），支持 Range
    wait_proxy_ready(&app, live_id).await;
    let (status, headers, _) =
        request(&app, "GET", &format!("/api/media/{live_id}/view"), &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
    let (status, headers, _) = request(
        &app,
        "GET",
        &format!("/api/media/{live_id}/view"),
        &[("Range", "bytes=0-3")],
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert!(
        headers[header::CONTENT_RANGE]
            .to_str()
            .unwrap()
            .starts_with("bytes 0-3/")
    );

    // 伴生视频不出现在 feed 里（列表只有 2 项）
    let feed = get_json(&app, "/api/feed?limit=50").await;
    let feed_media: Vec<i64> = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["type"] == "media")
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(
        feed_media.len(),
        2,
        "feed 不应出现 Live 伴生视频: {feed_media:?}"
    );
}
