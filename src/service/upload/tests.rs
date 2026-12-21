//! 上传服务配额预订单测。

use std::sync::Arc;

use super::UploadService;
use crate::config::{Config, WebMode};
use crate::error::AppError;
use crate::repository::media::MediaRepository;

fn test_config(min_free_bytes: u64) -> Config {
    let tmp = std::env::temp_dir().join(format!(
        "shiguang-upload-test-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    Config {
        deploy_mode: crate::config::DeployMode::Public,
        bind_ip: None,
        trusted_proxies: crate::client_ip::TrustedProxies::default(),
        media_dir: tmp.clone(),
        data_dir: tmp,
        port: 0,
        admin_password: None,
        upload_password: None,
        viewer_password: None,
        upload_max_concurrency: 4,
        min_free_bytes,
        proxy_max_bytes: 0,
        backup_interval_hours: 0,
        backup_keep: 7,
        storage_quota_bytes: 0,
        upload_rate_per_min: 0,
        write_rate_per_min: 0,
        proxy_fail_cooldown_secs: 0,
        slow_step_ms: 100,
        slow_request_ms: 500,
        cors_allow_origin: None,
        web_mode: WebMode::Embed,
        web_dir: None,
        https_port: 0,
        http3_enabled: false,
        tls_cert: None,
        tls_key: None,
        ffmpeg: None,
        ffprobe: None,
        trash_days: 30,
    }
}

async fn pool() -> sqlx::SqlitePool {
    let pool = sqlx::SqlitePool::connect_lazy("sqlite::memory:").unwrap();
    // total_file_size 需要 media 表
    sqlx::query(
        "CREATE TABLE media (id INTEGER PRIMARY KEY, file_size INTEGER NOT NULL DEFAULT 0, \
         deleted_at INTEGER, live_companion_of INTEGER)",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

#[tokio::test]
async fn quota_reservation_prevents_concurrent_oversell() {
    let mut config = test_config(0);
    config.storage_quota_bytes = 100;
    let pool = pool().await;
    let service = UploadService::new(
        Arc::new(config),
        MediaRepository::new(pool),
        crate::service::hash::new_known_hashes(),
    );
    let first = service.reserve_quota(60).await;
    assert!(first.is_ok());
    // 预留 60 后剩余 40，第二个请求要 60 应被拒绝
    assert!(matches!(
        service.reserve_quota(60).await,
        Err(AppError::InsufficientStorage(_))
    ));
    drop(first);
    // 释放预留后可再次通过
    assert!(service.reserve_quota(60).await.is_ok());
}

#[tokio::test]
async fn rate_limit_counts_per_ip() {
    let mut config = test_config(0);
    config.upload_rate_per_min = 2;
    let pool = pool().await;
    let service = UploadService::new(
        Arc::new(config),
        MediaRepository::new(pool),
        crate::service::hash::new_known_hashes(),
    );
    let ip1: std::net::IpAddr = "10.0.0.1".parse().unwrap();
    let ip2: std::net::IpAddr = "10.0.0.2".parse().unwrap();
    assert!(service.check_rate(Some(ip1)).is_ok());
    assert!(service.check_rate(Some(ip1)).is_ok());
    assert!(matches!(
        service.check_rate(Some(ip1)),
        Err(AppError::TooManyRequests(_))
    ));
    // 另一个 IP 不受影响
    assert!(service.check_rate(Some(ip2)).is_ok());
    // 没有 IP（测试 oneshot）跳过限流
    assert!(service.check_rate(None).is_ok());
}
