//! 迁移后的索引清理：确保冗余索引已删除，关键查询索引仍在。

use shiguang::repository::db;
use tempfile::TempDir;

async fn index_names() -> Vec<String> {
    let tmp = TempDir::new().unwrap();
    let pool = db::connect(&tmp.path().join("schema.db")).await.unwrap();
    db::migrate(&pool).await.unwrap();
    sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn redundant_indexes_are_dropped_and_key_indexes_remain() {
    let names = index_names().await;
    for dropped in [
        "idx_media_tag_tag",
        "idx_media_taken_at",
        "idx_media_created_at",
    ] {
        assert!(!names.iter().any(|n| n == dropped), "{dropped} 应已删除");
    }
    for kept in [
        "idx_media_tag_source",
        "idx_media_visible_taken",
        "idx_media_visible_created_at",
        "idx_media_local_md",
        "idx_media_live_companion",
        "idx_post_status_published",
        "idx_post_media_media",
    ] {
        assert!(names.iter().any(|n| n == kept), "{kept} 应保留");
    }
}
