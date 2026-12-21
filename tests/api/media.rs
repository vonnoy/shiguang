use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn scan_serves_timeline_thumbs_files_and_resumes() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();

    write_jpeg(&media.join("a.jpg"), 640, 480, [200, 60, 40]);
    write_png(&media.join("b.png"), 320, 240, [40, 160, 90]);
    write_jpeg(&media.join("2024/trip/c.jpg"), 500, 500, [50, 90, 220]);

    // 必须被跳过的目录：依赖目录 / 隐藏目录 / 数据目录
    write_jpeg(&media.join("node_modules/pkg/x.jpg"), 100, 100, [0, 0, 0]);
    write_jpeg(&media.join(".git/y.jpg"), 100, 100, [0, 0, 0]);
    write_jpeg(&media.join("data/thumbs/1/1.jpg"), 100, 100, [0, 0, 0]);
    std::fs::write(media.join("notes.txt"), "not media").unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();

    assert!(state.services.scanner.try_start());
    // 扫描进行中再触发应该返回 false（单任务）
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 3, "只应扫到 3 个媒体文件");
    assert_eq!(st.added, 3);
    assert_eq!(st.failed, 0);

    // --- 时间轴：limit=2 分页，两页拿全 3 条且不重复 ---
    let page1 = get_json(&app, "/api/media?limit=2").await;
    let items1 = page1["items"].as_array().unwrap();
    assert_eq!(items1.len(), 2);
    assert!(page1["next_cursor"].is_string());

    let cursor = page1["next_cursor"].as_str().unwrap();
    let page2 = get_json(&app, &format!("/api/media?limit=2&cursor={cursor}")).await;
    let items2 = page2["items"].as_array().unwrap();
    assert_eq!(items2.len(), 1);
    assert!(
        page2["next_cursor"].is_null(),
        "最后一页 next_cursor 应为 null"
    );

    let id1 = items1[0]["id"].as_i64().unwrap();
    let id2 = items1[1]["id"].as_i64().unwrap();
    let id3 = items2[0]["id"].as_i64().unwrap();
    assert!(
        id1 != id2 && id2 != id3 && id1 != id3,
        "分页不能出现重复条目"
    );

    // 正序第一页和倒序最后一条一致（最早的）
    let asc = get_json(&app, "/api/media?limit=1&direction=asc").await;
    assert_eq!(asc["items"][0]["id"].as_i64().unwrap(), id3);

    // 非法方向 / 非法游标 → 400
    let (status, _, _) = request(&app, "GET", "/api/media?direction=sideways", &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = request(&app, "GET", "/api/media?cursor=garbage", &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- 详情 + 缩略图 ---
    let first = &items1[0];
    let thumb_url = first["thumb_url"]
        .as_str()
        .expect("照片应生成缩略图")
        .to_string();
    let detail = get_json(&app, &format!("/api/media/{id1}")).await;
    assert_eq!(detail["taken_at_source"], "mtime");
    assert!(
        detail["path"].as_str().unwrap().ends_with(".jpg")
            || detail["path"].as_str().unwrap().ends_with(".png")
    );

    let (status, headers, thumb_bytes) = request(&app, "GET", &thumb_url, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(&thumb_bytes[..2], &[0xFF, 0xD8], "缩略图应是 JPEG");
    let decoded = image::load_from_memory(&thumb_bytes).unwrap();
    assert!(decoded.width().max(decoded.height()) <= 480);

    // --- 原文件：完整 200 ---
    let file_url = first["file_url"].as_str().unwrap().to_string();
    let rel_path = detail["path"].as_str().unwrap();
    let disk_bytes = std::fs::read(media.join(rel_path)).unwrap();
    let (status, headers, body) = request(&app, "GET", &file_url, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::ACCEPT_RANGES], "bytes");
    assert_eq!(
        headers[header::CONTENT_LENGTH]
            .to_str()
            .unwrap()
            .parse::<usize>()
            .unwrap(),
        disk_bytes.len()
    );
    assert_eq!(body, disk_bytes);

    // --- 原文件：Range 206 ---
    let (status, headers, body) = request(&app, "GET", &file_url, &[("Range", "bytes=0-3")]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        headers[header::CONTENT_RANGE].to_str().unwrap(),
        format!("bytes 0-3/{}", disk_bytes.len())
    );
    assert_eq!(body, &disk_bytes[..4]);

    // --- 原文件：后缀 Range ---
    let (status, headers, body) = request(&app, "GET", &file_url, &[("Range", "bytes=-2")]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        headers[header::CONTENT_RANGE].to_str().unwrap(),
        format!(
            "bytes {}-{}/{}",
            disk_bytes.len() - 2,
            disk_bytes.len() - 1,
            disk_bytes.len()
        )
    );
    assert_eq!(body, &disk_bytes[disk_bytes.len() - 2..]);

    // --- 原文件：越界 Range 416 ---
    let (status, headers, _) =
        request(&app, "GET", &file_url, &[("Range", "bytes=99999999-")]).await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        headers[header::CONTENT_RANGE].to_str().unwrap(),
        format!("bytes */{}", disk_bytes.len())
    );

    // --- 不存在的 id / API 路径 → JSON 404；SPA 路由回退 index.html；缺资源 404 ---
    let (status, _, body) = request(&app, "GET", "/api/media/99999", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let err: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(err["code"], 40401, "统一错误信封 code");
    assert_eq!(err["message"], "资源不存在");
    assert!(err["data"].is_null(), "错误响应 data 应为 null");

    let (status, headers, body) = request(&app, "GET", "/api/does-not-exist", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("application/json")
    );
    assert!(serde_json::from_slice::<serde_json::Value>(&body).is_ok());

    let (status, headers, body) = request(&app, "GET", "/media/123", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    assert!(String::from_utf8_lossy(&body).contains("shiguang spa"));

    let (status, _, _) = request(&app, "GET", "/missing.js", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // --- 断点续跑：第二次扫描全部跳过 ---
    assert!(state.services.scanner.try_start());
    let st2 = wait_scan(&state).await;
    assert_eq!(st2.added, 0);
    assert_eq!(st2.updated, 0);
    assert_eq!(st2.skipped, 3);

    // --- 文件变了（大小不同）→ 只更新这一条，并重新生成缩略图 ---
    write_jpeg(&media.join("a.jpg"), 800, 600, [10, 20, 30]);
    assert!(state.services.scanner.try_start());
    let st3 = wait_scan(&state).await;
    assert_eq!(st3.added, 0);
    assert_eq!(st3.updated, 1);
    assert_eq!(st3.skipped, 2);

    // --- 扫描接口 ---
    let scan_status = get_json(&app, "/api/scan").await;
    assert_eq!(scan_status["running"], false);
    assert_eq!(scan_status["total"], 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn exif_datetime_and_orientation_are_applied() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();

    // 原图 320x240（横），EXIF 方向 6 = 顺时针旋转 90° → 显示为 240x320 竖图
    let jpeg = jpeg_with_exif(6, "2021:07:15 09:30:00");
    std::fs::write(media.join("phone.jpg"), &jpeg).unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 1);
    assert_eq!(st.failed, 0);

    let list = get_json(&app, "/api/media").await;
    let item = &list["items"][0];
    let expected_taken = chrono::NaiveDate::from_ymd_opt(2021, 7, 15)
        .unwrap()
        .and_hms_opt(9, 30, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .single()
        .unwrap()
        .timestamp();
    assert_eq!(item["taken_at"].as_i64().unwrap(), expected_taken);
    // EXIF 方向 6 把 320x240 转成 240x320
    assert_eq!(item["width"].as_i64().unwrap(), 240);
    assert_eq!(item["height"].as_i64().unwrap(), 320);

    let id = item["id"].as_i64().unwrap();
    let detail = get_json(&app, &format!("/api/media/{id}")).await;
    assert_eq!(detail["taken_at_source"], "exif");

    // 缩略图也应该是转正后的竖图（宽 240 高 320，原图小于 480 不放大）
    let thumb_url = item["thumb_url"].as_str().unwrap();
    let (status, _, bytes) = request(&app, "GET", thumb_url, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let thumb = image::load_from_memory(&bytes).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (240, 320));
}

#[tokio::test(flavor = "multi_thread")]
async fn home_overview_today_on_this_day_and_ingest_banner() {
    use chrono::{Datelike, Days, Local, NaiveDate};

    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();

    let today = Local::now().date_naive();
    let year = today.year();
    let exif_at = |d: NaiveDate| format!("{} 12:00:00", d.format("%Y:%m:%d"));
    // 去年/前年同月同日
    let last_year = NaiveDate::from_ymd_opt(year - 1, today.month(), today.day())
        .expect("今天不是 2 月 29 日时去年同月同日一定存在");
    let two_years = NaiveDate::from_ymd_opt(year - 2, today.month(), today.day()).unwrap();
    // 去年但日期不同（昨天）
    let other_day = (today - Days::new(1))
        .with_year(year - 1)
        .expect("昨天换算到去年");

    // 今天拍的（1 张，根目录）
    std::fs::write(media.join("today.jpg"), jpeg_with_exif(1, &exif_at(today))).unwrap();
    // 去年同月同日（trip/ 下 2 张）
    std::fs::create_dir_all(media.join("trip")).unwrap();
    std::fs::write(
        media.join("trip/old1.jpg"),
        jpeg_with_exif(1, &exif_at(last_year)),
    )
    .unwrap();
    std::fs::write(
        media.join("trip/old2.jpg"),
        jpeg_with_exif(1, &exif_at(last_year)),
    )
    .unwrap();
    // 前年同月同日（trip/deep/ 下 1 张）
    std::fs::create_dir_all(media.join("trip/deep")).unwrap();
    std::fs::write(
        media.join("trip/deep/older.jpg"),
        jpeg_with_exif(1, &exif_at(two_years)),
    )
    .unwrap();
    // 去年但不是同月同日（根目录，不应进"那年今日"）
    std::fs::write(
        media.join("other.jpg"),
        jpeg_with_exif(1, &exif_at(other_day)),
    )
    .unwrap();
    // 不是今天、也不是往年的同月同日：前年"昨天"
    // （不额外加文件，上面已经够覆盖）

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 5);
    assert_eq!(st.failed, 0);

    let home = get_json(&app, "/api/home").await;
    let today_str = today.format("%Y-%m-%d").to_string();
    assert_eq!(home["today_date"], today_str.as_str());

    // --- 今天 ---
    assert_eq!(home["today"]["mode"], "today");
    assert_eq!(home["today"]["date"], today_str.as_str());
    let today_items = home["today"]["items"].as_array().unwrap();
    assert_eq!(today_items.len(), 1);
    let today_id = today_items[0]["id"].as_i64().unwrap();
    let detail = get_json(&app, &format!("/api/media/{today_id}")).await;
    assert_eq!(detail["path"], "today.jpg");

    // --- 那年今日：年份倒序，去年 2 张、前年 1 张，不同日期的那个不出现 ---
    let otd = home["on_this_day"].as_array().unwrap();
    assert_eq!(otd.len(), 2);
    assert_eq!(otd[0]["year"].as_i64().unwrap(), (year - 1) as i64);
    assert_eq!(otd[0]["total"].as_i64().unwrap(), 2);
    assert_eq!(otd[0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(otd[1]["year"].as_i64().unwrap(), (year - 2) as i64);
    assert_eq!(otd[1]["total"].as_i64().unwrap(), 1);
    for group in otd {
        for item in group["items"].as_array().unwrap() {
            let id = item["id"].as_i64().unwrap();
            let d = get_json(&app, &format!("/api/media/{id}")).await;
            let p = d["path"].as_str().unwrap();
            assert!(p.starts_with("trip/"), "那年今日里不该出现 {p}");
            assert_ne!(p, "other.jpg");
        }
    }

    // --- 新入库横幅：今天入库 5 张；来源按条数降序，条数相同按名字：trip 2、根目录 2、trip/deep 1 ---
    assert_eq!(home["ingest"]["count"].as_i64().unwrap(), 5);
    let sources = home["ingest"]["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 3);
    assert_eq!(sources[0]["name"], "trip");
    assert_eq!(sources[0]["count"].as_i64().unwrap(), 2);
    assert_eq!(sources[1]["name"], "根目录");
    assert_eq!(sources[1]["count"].as_i64().unwrap(), 2);
    assert_eq!(sources[2]["name"], "trip/deep");
    assert_eq!(sources[2]["count"].as_i64().unwrap(), 1);

    // --- 迁移 0002 的回填 SQL 对阶段一老数据有效（把本地日期列清空后跑同样的 UPDATE 能补回来）---
    sqlx::query("UPDATE media SET taken_local_md = NULL, taken_local_year = NULL")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE media SET \
            taken_local_md   = strftime('%m-%d', taken_at, 'unixepoch', 'localtime'), \
            taken_local_year = CAST(strftime('%Y', taken_at, 'unixepoch', 'localtime') AS INTEGER)",
    )
    .execute(&state.pool)
    .await
    .unwrap();
    let backfilled: Vec<(String, i64)> = sqlx::query_as(
        "SELECT taken_local_md, taken_local_year FROM media WHERE path = 'today.jpg'",
    )
    .fetch_all(&state.pool)
    .await
    .unwrap();
    assert_eq!(backfilled.len(), 1);
    assert_eq!(
        backfilled[0].0,
        format!("{:02}-{:02}", today.month(), today.day())
    );
    assert_eq!(backfilled[0].1, year as i64);
    let nulls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media WHERE taken_local_md IS NULL OR taken_local_year IS NULL",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(nulls, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn home_overview_recent_fallback_and_empty_library() {
    use chrono::{Days, Local};

    // --- 空库：empty 模式，不报错 ---
    let tmp_empty = TempDir::new().unwrap();
    let empty_state = setup(test_config(tmp_empty.path())).await;
    let empty_app = router::build_router(empty_state.clone()).unwrap();
    assert!(empty_state.services.scanner.try_start());
    wait_scan(&empty_state).await;
    let empty_home = get_json(&empty_app, "/api/home").await;
    assert_eq!(empty_home["today"]["mode"], "empty");
    assert!(empty_home["today"]["date"].is_null());
    assert_eq!(empty_home["today"]["items"].as_array().unwrap().len(), 0);
    assert_eq!(empty_home["on_this_day"].as_array().unwrap().len(), 0);
    assert_eq!(empty_home["ingest"]["count"].as_i64().unwrap(), 0);

    // --- 只有很久以前的照片：今天没内容 → 退到"最近"那一天 ---
    let tmp = TempDir::new().unwrap();
    let config = test_config(tmp.path());
    let media = config.media_dir.clone();
    let today = Local::now().date_naive();
    let old_day = today - Days::new(120); // 120 天前，肯定不是今天
    let exif = format!("{} 12:00:00", old_day.format("%Y:%m:%d"));
    // other.jpg 更早；recent.jpg 是较新的一天 —— 按 mtime 兜底排序时用不到，这里都用 EXIF
    std::fs::write(media.join("older.jpg"), jpeg_with_exif(1, &exif)).unwrap();
    let recent_day = today - Days::new(3);
    let recent_exif = format!("{} 12:00:00", recent_day.format("%Y:%m:%d"));
    std::fs::write(media.join("recent.jpg"), jpeg_with_exif(1, &recent_exif)).unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    wait_scan(&state).await;

    let home = get_json(&app, "/api/home").await;
    assert_eq!(home["today"]["mode"], "recent");
    assert_eq!(
        home["today"]["date"].as_str().unwrap(),
        recent_day.format("%Y-%m-%d").to_string()
    );
    let items = home["today"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let id = items[0]["id"].as_i64().unwrap();
    let detail = get_json(&app, &format!("/api/media/{id}")).await;
    assert_eq!(detail["path"], "recent.jpg");
    // 3 天前不是"那年今日"
    assert_eq!(home["on_this_day"].as_array().unwrap().len(), 0);
    // 两张都是今天入库的
    assert_eq!(home["ingest"]["count"].as_i64().unwrap(), 2);
}

/// 阶段十一：Live Photo —— Android Motion Photo（JPEG 内嵌 MP4 提取）与 iOS 内容标识 UUID 配对。
#[tokio::test(flavor = "multi_thread")]
async fn phase11_live_photo_ios_and_android() {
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

    // 1) Android Motion Photo：JPEG + XMP(MicroVideoOffset) + 末尾内嵌 H.264/AAC MP4
    let mp4_path = tmp.path().join("motion_embed.mp4");
    run_ffmpeg(
        &ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x120:d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "64k",
            mp4_path.to_str().unwrap(),
        ],
    );
    let video_bytes = std::fs::read(&mp4_path).unwrap();
    let photo_path = media.join("ANDROID_MOTION.jpg");
    write_jpeg(&photo_path, 320, 240, [30, 120, 200]);
    let base_jpeg = std::fs::read(&photo_path).unwrap();
    let xmp = format!(
        "GCamera:MotionPhoto=\"1\" GCamera:MotionPhotoVersion=\"1\" GCamera:MicroVideoOffset=\"{}\"",
        video_bytes.len()
    );
    let mut com = vec![0xFF, 0xFE];
    com.extend_from_slice(&((2 + xmp.len()) as u16).to_be_bytes());
    com.extend_from_slice(xmp.as_bytes());
    let mut motion_jpeg = Vec::new();
    motion_jpeg.extend_from_slice(&base_jpeg[..2]);
    motion_jpeg.extend_from_slice(&com);
    motion_jpeg.extend_from_slice(&base_jpeg[2..]);
    motion_jpeg.extend_from_slice(&video_bytes);
    std::fs::write(&photo_path, &motion_jpeg).unwrap();

    // 2) iOS Live Photo：文件名不同，但照片和 MOV 里含相同的内容标识 UUID
    let uuid = "756B13AE-4C24-4E9E-BB8C-2059FD38B639";
    let still_path = media.join("ios_still.jpg");
    write_jpeg(&still_path, 320, 240, [180, 60, 40]);
    let still_base = std::fs::read(&still_path).unwrap();
    let photo_meta = format!("ContentIdentifier=\"{uuid}\"");
    let mut com2 = vec![0xFF, 0xFE];
    com2.extend_from_slice(&((2 + photo_meta.len()) as u16).to_be_bytes());
    com2.extend_from_slice(photo_meta.as_bytes());
    let mut still_out = Vec::new();
    still_out.extend_from_slice(&still_base[..2]);
    still_out.extend_from_slice(&com2);
    still_out.extend_from_slice(&still_base[2..]);
    std::fs::write(&still_path, still_out).unwrap();

    let mov_path = media.join("different_name.mov");
    run_ffmpeg(
        &ffmpeg,
        &[
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=green:s=160x120:d=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-an",
            "-metadata",
            &format!("comment={uuid}"),
            "-f",
            "mov",
            mov_path.to_str().unwrap(),
        ],
    );

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.total, 3, "Motion JPEG + iOS 照片 + MOV");
    assert_eq!(st.failed, 0, "扫描不应失败");
    assert_eq!(st.added, 3);

    let ids = media_ids_by_path(&app).await;
    assert!(
        ids.contains_key("ANDROID_MOTION.jpg"),
        "Android 照片应在列表"
    );
    assert!(ids.contains_key("ios_still.jpg"), "iOS 照片应在列表");
    assert!(
        !ids.contains_key("different_name.mov"),
        "配对的 MOV 应被隐藏"
    );

    // Android：提取出的实况视频可播放，原照片字节不变
    let android_id = ids["ANDROID_MOTION.jpg"];
    let detail = get_json(&app, &format!("/api/media/{android_id}")).await;
    let live = &detail["live_video"];
    assert!(
        live.is_object(),
        "Android Motion Photo 应识别出 live_video: {detail}"
    );
    assert_eq!(live["view_state"], "ready");
    assert_eq!(live["kind"], "video");
    let live_url = live["view_url"].as_str().unwrap().to_string();
    assert!(
        live_url.contains(&format!("/api/media/{android_id}/live")),
        "{live_url}"
    );
    assert!(data_dir.join(format!("live/{android_id}.mp4")).is_file());
    let (status, headers, body) = request(&app, "GET", &live_url, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
    assert_eq!(body, video_bytes, "浏览器兼容的内嵌 MP4 应原样提取");
    let (status, _, _) = request(&app, "GET", &live_url, &[("Range", "bytes=0-3")]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    let file_url = detail["file_url"].as_str().unwrap().to_string();
    let (status, _, file_body) = request(&app, "GET", &file_url, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file_body, motion_jpeg, "原照片文件不应被修改");

    // iOS：内容标识配对成功，详情返回伴生视频
    let ios_id = ids["ios_still.jpg"];
    let ios_detail = get_json(&app, &format!("/api/media/{ios_id}")).await;
    let ios_live = &ios_detail["live_video"];
    assert!(
        ios_live.is_object(),
        "iOS 内容标识应配对出 live_video: {ios_detail}"
    );
    assert_eq!(ios_live["kind"], "video");
    assert!(
        ios_live["view_url"]
            .as_str()
            .unwrap()
            .contains("/api/media/"),
        "{ios_live}"
    );
}
