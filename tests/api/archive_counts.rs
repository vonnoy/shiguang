//! 归档计数预聚合表（migrations/0014）的触发器维护测试：
//! 新增 / 软删 / 恢复 / 年月变更 / Live 伴生视频 / 物理删除 / 设备隐藏 都要与实时聚合结果一致。

use shiguang::repository::db;
use shiguang::repository::hidden::HiddenRepository;
use shiguang::repository::media::{MediaRepository, NewMedia};
use tempfile::TempDir;

fn sample(path: &str, md: &str, year: i64) -> NewMedia {
    NewMedia {
        path: path.to_string(),
        kind: "photo".to_string(),
        taken_at: 1_700_000_000,
        taken_at_source: "exif".to_string(),
        taken_local_md: md.to_string(),
        taken_local_year: year,
        duration_ms: None,
        width: Some(4000),
        height: Some(3000),
        file_size: 2_000_000,
        mtime: 1_700_000_000,
        gps_lat: None,
        gps_lon: None,
        video_codec: None,
        audio_codec: None,
        content_hash: None,
        perceptual_hash: None,
    }
}

async fn counts(repo: &MediaRepository, viewer: Option<&str>) -> Vec<(i64, String, i64)> {
    repo.archive_counts(viewer)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.year, r.month, r.count))
        .collect()
}

#[tokio::test]
async fn archive_counts_summary_tracks_media_changes() {
    let tmp = TempDir::new().unwrap();
    let pool = db::connect(&tmp.path().join("archive.db")).await.unwrap();
    db::migrate(&pool).await.unwrap();
    let repo = MediaRepository::new(pool.clone());
    let hidden = HiddenRepository::new(pool.clone());

    let a = repo.insert(&sample("a.jpg", "03-15", 2025)).await.unwrap();
    let b = repo.insert(&sample("b.jpg", "03-20", 2025)).await.unwrap();
    let c = repo.insert(&sample("c.jpg", "05-01", 2024)).await.unwrap();
    let full = vec![(2025, "03".to_string(), 2), (2024, "05".to_string(), 1)];
    assert_eq!(counts(&repo, None).await, full);

    // 设备隐藏：只影响该设备，其他设备不受影响
    hidden.hide("dev-a", b, "private", 1).await.unwrap();
    assert_eq!(
        counts(&repo, Some("dev-a")).await,
        vec![(2025, "03".to_string(), 1), (2024, "05".to_string(), 1)]
    );
    assert_eq!(counts(&repo, Some("dev-b")).await, full);

    // 软删：计数减少；某设备过滤后该月归零则不再返回
    sqlx::query("UPDATE media SET deleted_at = 100 WHERE id = ?")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        counts(&repo, None).await,
        vec![(2025, "03".to_string(), 1), (2024, "05".to_string(), 1)]
    );
    assert_eq!(
        counts(&repo, Some("dev-a")).await,
        vec![(2024, "05".to_string(), 1)]
    );

    // 恢复
    sqlx::query("UPDATE media SET deleted_at = NULL WHERE id = ?")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(counts(&repo, None).await, full);

    // 年月变更（重新定位 / 元数据刷新）：旧桶 -1、新桶 +1
    sqlx::query("UPDATE media SET taken_local_md = '07-04', taken_local_year = 2023 WHERE id = ?")
        .bind(c)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        counts(&repo, None).await,
        vec![(2025, "03".to_string(), 2), (2023, "07".to_string(), 1)]
    );

    // Live Photo 伴生视频：设为伴生后移出统计，物理删除伴生不影响计数
    let d = repo.insert(&sample("d.jpg", "03-16", 2025)).await.unwrap();
    assert_eq!(counts(&repo, None).await[0].2, 3);
    sqlx::query("UPDATE media SET live_companion_of = ? WHERE id = ?")
        .bind(a)
        .bind(d)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(counts(&repo, None).await[0].2, 2);
    sqlx::query("DELETE FROM media WHERE id = ?")
        .bind(d)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(counts(&repo, None).await[0].2, 2);

    // 物理删除 / 隐藏行随外键级联删除后，归零的年月从结果中消失
    sqlx::query("DELETE FROM media WHERE id = ?")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        counts(&repo, None).await,
        vec![(2025, "03".to_string(), 1), (2023, "07".to_string(), 1)]
    );
    sqlx::query("DELETE FROM media WHERE id = ?")
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(counts(&repo, None).await, vec![(2023, "07".to_string(), 1)]);
    assert_eq!(
        counts(&repo, Some("dev-a")).await,
        vec![(2023, "07".to_string(), 1)]
    );

    // 非归档字段的更新（如 missing_at）不应改变计数
    sqlx::query("UPDATE media SET missing_at = 1 WHERE id = ?")
        .bind(c)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(counts(&repo, None).await, vec![(2023, "07".to_string(), 1)]);
}
