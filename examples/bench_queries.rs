//! 大库查询基准：在临时 SQLite 里生成 N 条合成媒体，测量高频查询（时间轴游标分页、
//! 归档统计、那年今日、邻居、今天新增等）的耗时，输出 p50 / p95 / max。
//!
//! 用法：
//!   cargo run --release --example bench_queries -- [总条数=100000] [每项迭代次数=20]
//!
//! 说明：数据直接批量写入数据库（不走扫描管线），只用来观察 SQL / 索引 / 参数绑定的开销；
//! 不涉及磁盘文件与缩略图生成。结果可复制到 docs 作为基线，对比后续优化。

use std::time::{Duration, Instant};

use chrono::{Datelike, TimeZone, Utc};
use tempfile::TempDir;

use shiguang::repository::media::MediaRepository;
use shiguang::repository::{StreamFilter, db};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

async fn time_it<F, Fut, T>(name: &str, iters: usize, mut f: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = T>,
{
    // 预热一次（打开语句缓存 / 页缓存）
    let _ = f().await;
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = Instant::now();
        let _ = f().await;
        samples.push(start.elapsed());
    }
    samples.sort();
    let p50 = samples[samples.len() / 2];
    let p95 = samples[(samples.len() * 95 / 100).min(samples.len() - 1)];
    let max = *samples.last().unwrap();
    println!(
        "{name:<44} p50={:>8.3}ms  p95={:>8.3}ms  max={:>8.3}ms",
        ms(p50),
        ms(p95),
        ms(max)
    );
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let total: i64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let iters: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(20);

    let tmp = TempDir::new()?;
    let db_path = tmp.path().join("bench.db");
    let pool = db::connect(&db_path).await?;
    db::migrate(&pool).await?;

    println!("生成 {total} 条合成媒体 → {}", db_path.display());
    let seed_start = Instant::now();
    let mut tx = pool.begin().await?;
    // 时间跨度：2020-01-01 起约 6 年；created_at 分布在最近 300 天（模拟"今天新增"横幅）
    let base_ts = Utc
        .with_ymd_and_hms(2020, 1, 1, 0, 0, 0)
        .unwrap()
        .timestamp();
    let span = 6 * 365 * 86_400i64;
    let now = Utc::now().timestamp();
    for i in 0..total {
        let taken_at = base_ts + (i * span / total.max(1));
        let dt = Utc
            .timestamp_opt(taken_at, 0)
            .single()
            .unwrap_or_else(Utc::now);
        let md = format!("{:02}-{:02}", dt.month(), dt.day());
        let year = dt.year() as i64;
        let created_at = now - 300 * 86_400 + (i % 300) * 86_400;
        let path = format!("photos/{:04}/{:02}/IMG_{:07}.jpg", dt.year(), dt.month(), i);
        let thumb = format!("thumbs/{}/{:02}/{}.jpg", i % 256, i % 100, i);
        sqlx::query(
            "INSERT INTO media (path, kind, taken_at, taken_at_source, taken_local_md, taken_local_year, \
             width, height, file_size, mtime, thumb_path, reviewed, created_at, live_checked, gps_checked) \
             VALUES (?, 'photo', ?, 'exif', ?, ?, 4000, 3000, ?, ?, ?, 0, ?, 0, 0)",
        )
        .bind(&path)
        .bind(taken_at)
        .bind(&md)
        .bind(year)
        .bind(2_500_000i64 + (i % 1000) * 1000)
        .bind(created_at)
        .bind(Some(thumb))
        .bind(created_at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    println!("写入完成，用时 {:.2}s", seed_start.elapsed().as_secs_f64());

    let repo = MediaRepository::new(pool.clone());
    let viewer = Some("bench-viewer");

    // 游标：拿首屏最后一条
    let first_page = repo.list_stream(StreamFilter::None, true, 60, None).await?;
    let anchor = first_page.last().expect("应有数据").clone();

    time_it("list_stream 首屏", iters, || {
        let repo = &repo;
        async move { repo.list_stream(StreamFilter::None, true, 60, None).await }
    })
    .await;
    time_it("list_stream 首屏 + 排除隐藏设备", iters, || {
        let repo = &repo;
        async move { repo.list_stream(StreamFilter::None, true, 60, viewer).await }
    })
    .await;
    time_it("list_stream 游标翻页（第 2 页）", iters, || {
        let repo = &repo;
        let filter = StreamFilter::DescLt {
            ts: anchor.taken_at,
            id: Some(anchor.id),
        };
        async move { repo.list_stream(filter, true, 60, None).await }
    })
    .await;
    time_it("list_stream 正序首屏", iters, || {
        let repo = &repo;
        async move { repo.list_stream(StreamFilter::None, false, 60, None).await }
    })
    .await;
    time_it("list_page 首屏", iters, || {
        let repo = &repo;
        async move { repo.list_page(None, 60, true, None).await }
    })
    .await;
    time_it("archive_counts（归档统计）", iters, || {
        let repo = &repo;
        async move { repo.archive_counts(None).await }
    })
    .await;
    time_it("on_this_day_years（那年今日）", iters, || {
        let repo = &repo;
        async move { repo.on_this_day_years("12-26", 2027, 5, None).await }
    })
    .await;
    time_it("on_this_day_years + 排除隐藏设备", iters, || {
        let repo = &repo;
        async move { repo.on_this_day_years("12-26", 2027, 5, viewer).await }
    })
    .await;
    time_it("latest", iters, || {
        let repo = &repo;
        async move { repo.latest(None).await }
    })
    .await;
    time_it("neighbors（详情左右切换）", iters, || {
        let repo = &repo;
        let anchor = anchor.clone();
        async move { repo.neighbors(&anchor, None).await }
    })
    .await;
    time_it("paths_created_between（今天新增）", iters, || {
        let repo = &repo;
        async move {
            repo.paths_created_between(now - 86_400, now + 86_400, None)
                .await
        }
    })
    .await;

    // 打印时间轴主查询的查询计划，确认命中索引
    println!("\nEXPLAIN QUERY PLAN（list_stream 首屏）：");
    let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT id, path, kind, taken_at FROM media INDEXED BY idx_media_visible_taken \
         WHERE deleted_at IS NULL AND live_companion_of IS NULL \
         ORDER BY taken_at DESC, id DESC LIMIT 61",
    )
    .fetch_all(&pool)
    .await?;
    for (_, _, _, detail) in plan {
        println!("  {detail}");
    }
    println!("EXPLAIN QUERY PLAN（archive_counts）：");
    let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT taken_local_year AS year, substr(taken_local_md, 1, 2) AS month, \
         COUNT(*) FROM media INDEXED BY idx_media_visible_archive \
         WHERE deleted_at IS NULL AND live_companion_of IS NULL \
           AND taken_local_year IS NOT NULL AND taken_local_md IS NOT NULL \
         GROUP BY taken_local_year, substr(taken_local_md, 1, 2) ORDER BY year DESC, month DESC",
    )
    .fetch_all(&pool)
    .await?;
    for (_, _, _, detail) in plan {
        println!("  {detail}");
    }
    drop(pool);
    Ok(())
}
