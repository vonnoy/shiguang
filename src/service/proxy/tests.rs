use super::*;
use std::time::SystemTime;

#[test]
fn ext_and_photo_proxy_detection() {
    assert_eq!(ext_lower("a/b/IMG_1.HEIC"), "heic");
    assert!(needs_photo_proxy("x.HEIF"));
    assert!(!needs_photo_proxy("x.jpg"));
}

#[test]
fn video_browser_safety() {
    assert!(video_is_browser_safe("a.mp4", Some("h264"), Some("aac")));
    assert!(video_is_browser_safe("a.mov", Some("h264"), None));
    assert!(!video_is_browser_safe("a.mov", Some("hevc"), Some("aac")));
    assert!(!video_is_browser_safe(
        "a.mp4",
        Some("h264"),
        Some("pcm_s16le")
    ));
    assert!(video_is_browser_safe("a.webm", Some("vp9"), Some("opus")));
    assert!(!video_is_browser_safe("a.mkv", Some("h264"), Some("aac")));
    assert!(!video_is_browser_safe("a.avi", Some("mpeg4"), Some("mp3")));
    // 编码未知：mp4/mov 按可播放处理，mkv/avi 仍走代理
    assert!(video_is_browser_safe("a.mp4", None, None));
    assert!(!video_is_browser_safe("a.mkv", None, None));
}

#[test]
fn proxy_rel_path_shards_by_id() {
    assert_eq!(proxy_rel_path(1, "photo"), "proxies/1/1.v4.jpg");
    assert_eq!(proxy_rel_path(256, "video"), "proxies/0/256.v4.mp4");
}

#[tokio::test]
async fn cache_limit_removes_oldest_files() {
    use std::time::Duration;
    let tmp = tempfile::tempdir().unwrap();
    let media_dir = tmp.path().join("media");
    let data_dir = media_dir.join("data");
    std::fs::create_dir_all(data_dir.join("proxies")).unwrap();
    let config = Config {
        deploy_mode: crate::config::DeployMode::Public,
        bind_ip: None,
        trusted_proxies: crate::client_ip::TrustedProxies::default(),
        media_dir: std::fs::canonicalize(&media_dir).unwrap(),
        data_dir: std::fs::canonicalize(&data_dir).unwrap(),
        port: 0,
        admin_password: None,
        upload_password: None,
        viewer_password: None,
        upload_max_concurrency: 4,
        min_free_bytes: 0,
        proxy_max_bytes: 100,
        backup_interval_hours: 0,
        backup_keep: 7,
        storage_quota_bytes: 0,
        upload_rate_per_min: 0,
        write_rate_per_min: 0,
        proxy_fail_cooldown_secs: 0,
        slow_step_ms: 100,
        slow_request_ms: 500,
        cors_allow_origin: None,
        web_mode: crate::config::WebMode::Embed,
        web_dir: None,
        https_port: 0,
        http3_enabled: false,
        tls_cert: None,
        tls_key: None,
        ffmpeg: None,
        ffprobe: None,
        trash_days: 30,
    };
    let old = config.data_dir.join("proxies/old.jpg");
    let new = config.data_dir.join("proxies/new.jpg");
    std::fs::write(&old, vec![1u8; 80]).unwrap();
    std::fs::write(&new, vec![2u8; 80]).unwrap();
    let f = std::fs::OpenOptions::new().write(true).open(&old).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    drop(f);
    let pool = sqlx::SqlitePool::connect_lazy("sqlite::memory:").unwrap();
    let service = ProxyService::new(
        Arc::new(config),
        MediaRepository::new(pool),
        Arc::new(FfmpegClient::new(None, None)),
    );
    let removed = service.enforce_cache_limit().await;
    assert_eq!(removed, 1);
    assert!(!old.exists(), "最旧缓存应被清理");
    assert!(new.exists(), "较新的缓存应保留");
}

#[test]
fn preview_dimensions_bounds_to_4k() {
    assert!(preview_dimensions_ok(Some(1920), Some(1080)));
    assert!(preview_dimensions_ok(Some(1080), Some(1920)));
    assert!(preview_dimensions_ok(Some(3840), Some(2160)));
    assert!(!preview_dimensions_ok(Some(2160), Some(3840)));
    assert!(!preview_dimensions_ok(Some(7680), Some(4320)));
    assert!(preview_dimensions_ok(None, None));
}

fn heic_row(id: i64) -> MediaRow {
    MediaRow {
        id,
        path: format!("clip-{id}.heic"),
        kind: "photo".to_string(),
        taken_at: 0,
        taken_at_source: "mtime".to_string(),
        taken_local_md: None,
        taken_local_year: None,
        duration_ms: None,
        width: None,
        height: None,
        file_size: 10,
        mtime: 1,
        thumb_path: None,
        reviewed: 0,
        created_at: 0,
        proxy_path: None,
        video_codec: None,
        audio_codec: None,
        live_companion_of: None,
        live_video_path: None,
        live_checked: 0,
        deleted_at: None,
        trash_path: None,
        missing_at: None,
        content_hash: None,
        perceptual_hash: None,
    }
}

#[tokio::test]
async fn failed_proxy_enters_cooldown_until_forced() {
    let tmp = tempfile::tempdir().unwrap();
    let config = Config {
        deploy_mode: crate::config::DeployMode::Public,
        bind_ip: None,
        trusted_proxies: crate::client_ip::TrustedProxies::default(),
        media_dir: tmp.path().to_path_buf(),
        data_dir: tmp.path().to_path_buf(),
        port: 0,
        admin_password: None,
        upload_password: None,
        viewer_password: None,
        upload_max_concurrency: 4,
        min_free_bytes: 0,
        proxy_max_bytes: 0,
        backup_interval_hours: 0,
        backup_keep: 7,
        storage_quota_bytes: 0,
        upload_rate_per_min: 0,
        write_rate_per_min: 0,
        proxy_fail_cooldown_secs: 300,
        slow_step_ms: 100,
        slow_request_ms: 500,
        cors_allow_origin: None,
        web_mode: crate::config::WebMode::Embed,
        web_dir: None,
        https_port: 0,
        http3_enabled: false,
        tls_cert: None,
        tls_key: None,
        ffmpeg: None,
        ffprobe: None,
        trash_days: 30,
    };
    let pool = sqlx::SqlitePool::connect_lazy("sqlite::memory:").unwrap();
    let service = Arc::new(ProxyService::new(
        Arc::new(config),
        MediaRepository::new(pool),
        Arc::new(FfmpegClient::new(None, None)),
    ));
    let row = heic_row(42);
    // 没有 ffmpeg：任务启动后很快失败并记录失败原因
    assert_eq!(
        service.ensure_started(&row, false).unwrap(),
        ViewState::Pending
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while service.progress_for(42).is_some() && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // 冷却期内直接返回失败，不再启动新任务
    match service.ensure_started(&row, false).unwrap() {
        ViewState::Failed(msg) => assert!(msg.contains("ffmpeg"), "msg={msg}"),
        other => panic!("expected Failed, got {other:?}"),
    }
    // force=true 忽略冷却重新尝试
    assert_eq!(
        service.ensure_started(&row, true).unwrap(),
        ViewState::Pending
    );
}
