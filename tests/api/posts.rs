use crate::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn posts_draft_publish_featured_feed_and_media_links() {
    use chrono::{Days, Local};

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();

    let today = Local::now().date_naive();
    let exif_at = |days_ago: u64| {
        let d = today - Days::new(days_ago);
        format!("{} 12:00:00", d.format("%Y:%m:%d"))
    };
    // p1..p6：分别拍于 6、5、4、3、2、1 天前（全部在"现在"之前，避免凌晨跑测试时"今天 12:00"变成未来时间）
    for i in 1..=6u64 {
        std::fs::write(
            media.join(format!("p{i}.jpg")),
            jpeg_with_exif(1, &exif_at(7 - i)),
        )
        .unwrap();
    }

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 6);
    assert_eq!(st.failed, 0);

    let ids = media_ids_by_path(&app).await;
    let (p1, p2, p3, p4, p5, p6) = (
        ids["p1.jpg"],
        ids["p2.jpg"],
        ids["p3.jpg"],
        ids["p4.jpg"],
        ids["p5.jpg"],
        ids["p6.jpg"],
    );
    let auth = [("X-Admin-Password", "pw")];

    // --- 随手圈 5 张建草稿：顺序、封面（默认第一张）、拍摄范围都自动算好 ---
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [p1, p2, p3, p4, p5] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let draft = parse_data(&body);
    let post_id = draft["id"].as_i64().unwrap();
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["cover_media_id"].as_i64().unwrap(), p1);
    let draft_media: Vec<i64> = draft["media"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(draft_media, vec![p1, p2, p3, p4, p5]);
    let detail_p1 = get_json(&app, &format!("/api/media/{p1}")).await;
    let detail_p5 = get_json(&app, &format!("/api/media/{p5}")).await;
    assert_eq!(draft["taken_from"], detail_p1["taken_at"]);
    assert_eq!(draft["taken_to"], detail_p5["taken_at"]);

    // 草稿对浏览者不可见：详情 404、混合流里没有帖子、媒体详情里也没有所属帖子
    let (status, _, _) = request(&app, "GET", &format!("/api/posts/{post_id}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let feed = get_json(&app, "/api/feed?limit=50").await;
    assert!(
        feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["type"] == "media")
    );
    let d = get_json(&app, &format!("/api/media/{p1}")).await;
    assert_eq!(d["posts"].as_array().unwrap().len(), 0);

    // --- 后台写标题 + 200 字正文、调整顺序、换封面、标精选 ---
    let body_200 = "周末的下午，客厅里都是阳光。小猫趴在窗台上打盹，我们在沙发上看了一部老电影，谁也没说话，但觉得很好。后来去楼下买了热奶茶，回来的时候天已经黑了。这样的日子平淡得像白开水，可回想起来，好像每一个普通的周末都值得被记住，因为它们凑在一起就是我们全部的生活了。".chars().cycle().take(200).collect::<String>();
    assert_eq!(body_200.chars().count(), 200);
    let (status, _, body) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/posts/{post_id}"),
        &auth,
        Some(serde_json::json!({
            "title": "  周末的客厅  ",
            "body": body_200,
            "media_ids": [p3, p1, p2, p4, p5],
            "cover_media_id": p2,
            "featured": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let saved = parse_data(&body);
    assert_eq!(saved["title"], "周末的客厅");
    assert_eq!(saved["body"], body_200.as_str());
    assert_eq!(saved["featured"], true);
    assert_eq!(saved["cover_media_id"].as_i64().unwrap(), p2);
    let order: Vec<i64> = saved["media"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(order, vec![p3, p1, p2, p4, p5]);

    // --- 校验 ---
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/posts/{post_id}"),
        &auth,
        Some(serde_json::json!({ "title": "x", "body": "", "media_ids": [p1, p2], "cover_media_id": p6 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "封面不在帖子里应 400");
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/posts/{post_id}"),
        &auth,
        Some(serde_json::json!({ "title": "x", "body": "", "media_ids": [p1, 999999] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "不存在的媒体应 400");
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/posts/{post_id}"),
        &auth,
        Some(serde_json::json!({ "title": "标".repeat(101), "body": "", "media_ids": [p1] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "标题超长应 400");

    // --- 发布校验：没标题不能发 ---
    let (status, _, body) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &auth,
        Some(serde_json::json!({ "media_ids": [p6] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let second_id = parse_data(&body)["id"].as_i64().unwrap();
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{second_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "没标题不能发布");
    // 给它标题并发布（不标精选）
    let (status, _, _) = send_json(
        &app,
        "PUT",
        &format!("/api/admin/posts/{second_id}"),
        &auth,
        Some(serde_json::json!({ "title": "只有一张", "body": "短正文", "media_ids": [p6], "featured": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{second_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // --- 发布主帖 ---
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let published = parse_data(&body);
    assert_eq!(published["status"], "published");
    assert!(published["published_at"].as_i64().unwrap() > 0);
    assert_eq!(published["featured"], true);

    // --- 浏览者帖子详情：按帖子顺序 ---
    let detail = get_json(&app, &format!("/api/posts/{post_id}")).await;
    assert_eq!(detail["title"], "周末的客厅");
    assert_eq!(detail["body"], body_200.as_str());
    assert_eq!(detail["featured"], true);
    let detail_media: Vec<i64> = detail["media"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(detail_media, vec![p3, p1, p2, p4, p5]);

    // --- 混合流：帖子卡片字段 + 媒体卡片带所属帖子 ---
    let feed = get_json(&app, "/api/feed?limit=50").await;
    let items = feed["items"].as_array().unwrap();
    assert_eq!(items.len(), 8, "6 张媒体 + 2 篇帖子");
    let posts: Vec<&serde_json::Value> = items.iter().filter(|i| i["type"] == "post").collect();
    assert_eq!(posts.len(), 2);
    let card = posts
        .iter()
        .find(|p| p["id"].as_i64() == Some(post_id))
        .unwrap();
    assert_eq!(card["title"], "周末的客厅");
    assert_eq!(card["featured"], true);
    assert_eq!(card["media_count"], 5);
    assert_eq!(card["cover"]["id"].as_i64().unwrap(), p2);
    assert_eq!(card["taken_from"], detail_p1["taken_at"]);
    assert_eq!(card["taken_to"], detail_p5["taken_at"]);
    let excerpt = card["excerpt"].as_str().unwrap();
    assert_eq!(
        excerpt.chars().count(),
        91,
        "200 字正文摘要截 90 字加省略号"
    );
    assert!(excerpt.ends_with('…'));
    // 帖子按发布时间倒序排在媒体前面（刚发布的比过去几天的照片新）
    assert_eq!(items[0]["type"], "post");
    assert_eq!(items[0]["id"].as_i64().unwrap(), second_id);
    assert_eq!(items[1]["type"], "post");
    assert_eq!(items[1]["id"].as_i64().unwrap(), post_id);

    let by_id = |id: i64| {
        items
            .iter()
            .find(|i| i["type"] == "media" && i["id"].as_i64() == Some(id))
            .unwrap()
    };
    let in_main = by_id(p3)["posts"].as_array().unwrap();
    assert_eq!(in_main.len(), 1);
    assert_eq!(in_main[0]["id"].as_i64().unwrap(), post_id);
    assert_eq!(in_main[0]["title"], "周末的客厅");
    let only_second = by_id(p6)["posts"].as_array().unwrap();
    assert_eq!(only_second.len(), 1);
    assert_eq!(only_second[0]["id"].as_i64().unwrap(), second_id);

    // --- 分页不重不漏：每页 3 条翻完 == 一页 50 条 ---
    let full: Vec<(String, i64)> = items
        .iter()
        .map(|i| {
            (
                i["type"].as_str().unwrap().to_string(),
                i["id"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(crawl_feed(&app, 3, "desc").await, full);

    // --- 正序翻页同样不重不漏 ---
    let asc = crawl_feed(&app, 2, "asc").await;
    let mut reversed = full.clone();
    reversed.reverse();
    // 正序时同秒并列规则与倒序相反：帖子排在媒体之前 → 正序里帖子排在后面。
    // 这里两篇帖子发布时间（now）和媒体拍摄时间（12:00）不同秒，所以直接是倒序的镜像。
    assert_eq!(asc, reversed);

    // --- 媒体详情：列出所属帖子 ---
    let d3 = get_json(&app, &format!("/api/media/{p3}")).await;
    let refs = d3["posts"].as_array().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0]["id"].as_i64().unwrap(), post_id);
    let d6 = get_json(&app, &format!("/api/media/{p6}")).await;
    assert_eq!(d6["posts"][0]["id"].as_i64().unwrap(), second_id);

    // --- 锚点定位：从 p3 开始往更旧的方向取 ---
    let anchor = get_json(&app, &format!("/api/feed?anchor_media_id={p3}&limit=3")).await;
    let a_items = anchor["items"].as_array().unwrap();
    assert_eq!(a_items[0]["type"], "media");
    assert_eq!(a_items[0]["id"].as_i64().unwrap(), p3, "第一项就是锚点媒体");
    // p3 之后的（按倒序）：p2, p1, p6, p5, p4（帖子都是刚发布的，比 p3 新，不会出现）
    let a_rest: Vec<i64> = a_items[1..]
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(a_rest, vec![p2, p1]);
    // p3 比它更旧的就只剩 p2、p1 两张，取满 3 条后到底了
    assert!(anchor["next_cursor"].is_null());
    // 锚点 + cursor 同时给 → 400
    let (status, _, _) = request(
        &app,
        "GET",
        &format!("/api/feed?anchor_media_id={p3}&cursor=m:1:1"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- 撤回草稿：从浏览者流里消失、详情 404、媒体详情不再挂着它 ---
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/unpublish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse_data(&body)["status"], "draft");
    let (status, _, _) = request(&app, "GET", &format!("/api/posts/{post_id}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let feed = get_json(&app, "/api/feed?limit=50").await;
    assert_eq!(
        feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["type"] == "post")
            .count(),
        1
    );
    let d3 = get_json(&app, &format!("/api/media/{p3}")).await;
    assert_eq!(d3["posts"].as_array().unwrap().len(), 0);
    // 重新发布
    let (status, _, _) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/publish"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // --- 往帖子追加媒体（已在的跳过）---
    let (status, _, body) = send_json(
        &app,
        "POST",
        &format!("/api/admin/posts/{post_id}/media"),
        &auth,
        Some(serde_json::json!({ "media_ids": [p3, p6] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let appended = parse_data(&body);
    let order: Vec<i64> = appended["media"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(order, vec![p3, p1, p2, p4, p5, p6]);
    let detail_p6 = get_json(&app, &format!("/api/media/{p6}")).await;
    assert_eq!(
        appended["taken_to"], detail_p6["taken_at"],
        "p6 最新，拍摄范围跟着变"
    );

    // --- 后台列表 ---
    let list = get_json_auth(&app, "/api/admin/posts", "pw").await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let summary = list
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"].as_i64() == Some(post_id))
        .unwrap();
    assert_eq!(summary["status"], "published");
    assert_eq!(summary["featured"], true);
    assert_eq!(summary["media_count"], 6);
    assert_eq!(summary["media_ids"].as_array().unwrap().len(), 6);

    // --- 删除帖子：媒体还在，帖子没了 ---
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/posts/{second_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = request(&app, "GET", &format!("/api/posts/{second_id}"), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = request(&app, "GET", &format!("/api/media/{p6}"), &[]).await;
    assert_eq!(status, StatusCode::OK, "删帖子不删媒体文件");
    let (status, _, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/admin/posts/{second_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // 没带口令 → 401
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/api/admin/posts",
        &[],
        Some(serde_json::json!({ "media_ids": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn featured_post_resurfaces_after_three_days_and_joins_on_this_day() {
    use chrono::{Datelike, Local, NaiveDate};
    use shiguang::models::{CreatePostRequest, UpdatePostRequest};

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(tmp.path());
    config.admin_password = Some("pw".to_string());
    let media = config.media_dir.clone();

    // 选一个固定的本地时间轴：t0 = 2026-01-10 12:00:00（本地时区）
    let mk_ts = |y: i32, m: u32, d: u32, h: u32, mi: u32| -> (i64, String) {
        let nd = NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, mi, 0)
            .unwrap();
        let ts = nd.and_local_timezone(Local).single().unwrap().timestamp();
        (ts, nd.format("%Y:%m:%d %H:%M:%S").to_string())
    };
    let (t0, exif_a) = mk_ts(2026, 1, 10, 12, 0);
    let (_ta, exif_ta) = mk_ts(2026, 1, 10, 11, 0); // 早于 t0 一小时
    let (_tb, exif_tb) = mk_ts(2026, 1, 12, 12, 0); // t0 + 2 天
    let (_tc, exif_tc) = mk_ts(2026, 1, 13, 18, 0); // t0 + 3 天 6 小时（三天后涌入的新内容）
    let (_td, exif_td) = mk_ts(2026, 1, 13, 19, 0); // t0 + 3 天 7 小时
    let _ = exif_a;
    std::fs::write(media.join("a.jpg"), jpeg_with_exif(1, &exif_ta)).unwrap();
    std::fs::write(media.join("b.jpg"), jpeg_with_exif(1, &exif_tb)).unwrap();
    std::fs::write(media.join("c.jpg"), jpeg_with_exif(1, &exif_tc)).unwrap();
    std::fs::write(media.join("d.jpg"), jpeg_with_exif(1, &exif_td)).unwrap();

    let state = setup(config).await;
    let app = router::build_router(state.clone()).unwrap();
    assert!(state.services.scanner.try_start());
    let st = wait_scan(&state).await;
    assert_eq!(st.added, 4);
    assert_eq!(st.failed, 0);
    let ids = media_ids_by_path(&app).await;
    let (a, b, c, d) = (ids["a.jpg"], ids["b.jpg"], ids["c.jpg"], ids["d.jpg"]);

    // 两篇帖子都在 t0 发布：一篇精选（内容是一张 a），一篇普通（内容是一张 a）
    async fn make_post(
        posts: &shiguang::service::post::PostService,
        t0: i64,
        media_id: i64,
        title: &str,
        featured: bool,
    ) -> i64 {
        let detail = posts
            .admin_create(
                CreatePostRequest {
                    media_ids: vec![media_id],
                    title: String::new(),
                    body: String::new(),
                },
                t0,
            )
            .await
            .unwrap();
        posts
            .admin_update(
                detail.id,
                UpdatePostRequest {
                    title: title.to_string(),
                    body: "测试正文".to_string(),
                    media_ids: vec![media_id],
                    cover_media_id: None,
                    featured,
                },
                t0,
            )
            .await
            .unwrap();
        posts.admin_publish(detail.id, t0).await.unwrap();
        detail.id
    }
    let posts = state.services.post.clone();
    let featured_id = make_post(&posts, t0, a, "精选帖", true).await;
    let normal_id = make_post(&posts, t0, a, "普通帖", false).await;

    // ---- 三天后（t0 + 3 天 + 8 小时）：新内容 c、d 涌入 ----
    let t_after = t0 + 3 * 86400 + 8 * 3600;
    let keys = |items: &[shiguang::models::FeedItem]| -> Vec<(char, i64)> {
        items
            .iter()
            .map(|it| match it {
                shiguang::models::FeedItem::Media(m) => ('m', m.item.id),
                shiguang::models::FeedItem::Post(p) => ('p', p.id),
            })
            .collect()
    };

    let (items, _) = posts.feed(None, 20, true, t_after, None).await.unwrap();
    // 预期倒序：d(1/13 19:00), c(1/13 18:00), 精选帖(周期刻度 = t0+3天 = 1/13 12:00), b(1/12 12:00), 普通帖(t0=1/10 12:00, id 更大), a(1/10 11:00)
    assert_eq!(
        keys(&items),
        vec![
            ('m', d),
            ('m', c),
            ('p', featured_id),
            ('m', b),
            ('p', normal_id),
            ('m', a)
        ],
        "三天后新内容涌入，精选帖靠前出现（第 3 位），普通帖已沉到 b 后面"
    );

    // 如果取消精选，同一时刻它就会沉到 b 甚至普通帖后面
    posts
        .admin_update(
            featured_id,
            UpdatePostRequest {
                title: "精选帖".to_string(),
                body: "测试正文".to_string(),
                media_ids: vec![a],
                cover_media_id: None,
                featured: false,
            },
            t_after,
        )
        .await
        .unwrap();
    let (items, _) = posts.feed(None, 20, true, t_after, None).await.unwrap();
    assert_eq!(
        keys(&items),
        vec![
            ('m', d),
            ('m', c),
            ('m', b),
            ('p', normal_id),
            ('p', featured_id),
            ('m', a)
        ],
        "取消精选后按发布时间排在 b 之后"
    );
    // 重新标回精选
    posts
        .admin_update(
            featured_id,
            UpdatePostRequest {
                title: "精选帖".to_string(),
                body: "测试正文".to_string(),
                media_ids: vec![a],
                cover_media_id: None,
                featured: true,
            },
            t_after,
        )
        .await
        .unwrap();

    // ---- 同一时刻的分页（每页 2 条）：精选帖跨越游标时也不能重/漏 ----
    let mut crawled = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let (items, next) = posts
            .feed(cursor.as_deref(), 2, true, t_after, None)
            .await
            .unwrap();
        crawled.extend(keys(&items));
        match next {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    assert_eq!(
        crawled,
        vec![
            ('m', d),
            ('m', c),
            ('p', featured_id),
            ('m', b),
            ('p', normal_id),
            ('m', a)
        ]
    );

    // ---- 正序也要能翻完且顺序相反 ----
    let (asc, _) = posts.feed(None, 20, false, t_after, None).await.unwrap();
    let mut expected_asc = crawled.clone();
    expected_asc.reverse();
    assert_eq!(keys(&asc), expected_asc);

    // ---- 锚点定位：从 b 开始往更旧方向取 ----
    let (anchored, next) = posts
        .feed_from_media_anchor(b, 3, t_after, None)
        .await
        .unwrap();
    assert_eq!(keys(&anchored), vec![('m', b), ('p', normal_id), ('m', a)]);
    assert!(next.is_none());

    // ---- 帖子参与"那年今日"：去年今天发布的帖子出现在 /api/home 的年那今日里 ----
    let today = Local::now().date_naive();
    let year = today.year();
    let last_year = NaiveDate::from_ymd_opt(year - 1, today.month(), today.day()).unwrap();
    let last_year_noon = last_year
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_local_timezone(Local)
        .single()
        .unwrap()
        .timestamp();
    let detail = posts
        .admin_create(
            CreatePostRequest {
                media_ids: vec![a],
                title: String::new(),
                body: String::new(),
            },
            last_year_noon,
        )
        .await
        .unwrap();
    posts
        .admin_update(
            detail.id,
            UpdatePostRequest {
                title: "去年的今天".to_string(),
                body: "一年前的今天写的帖子".to_string(),
                media_ids: vec![a],
                cover_media_id: None,
                featured: false,
            },
            last_year_noon,
        )
        .await
        .unwrap();
    posts
        .admin_publish(detail.id, last_year_noon)
        .await
        .unwrap();

    let home = get_json(&app, "/api/home").await;
    let otd = home["on_this_day"].as_array().unwrap();
    let group = otd
        .iter()
        .find(|g| g["year"].as_i64() == Some((year - 1) as i64))
        .expect("去年今天只有帖子没有媒体，也要出现这一组");
    let posts = group["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0]["title"], "去年的今天");
    assert_eq!(posts[0]["id"].as_i64().unwrap(), detail.id);
    assert!(group["total"].as_i64().unwrap() >= 1);
}
