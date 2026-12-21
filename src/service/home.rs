//! 首页聚合：今天/最近、那年今日、新入库横幅、合集与自动合集入口。

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{Datelike, Days, Local, NaiveDate, Utc};

use crate::error::AppError;
use crate::models::{
    HomeOverview, IngestBanner, IngestSource, MediaItem, OnThisDayGroup, TodaySection,
};
use crate::repository::media::MediaRepository;
use crate::repository::post::PostRepository;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::collection::CollectionService;
use crate::service::post::PostService;

/// "今天 / 最近"最多展示多少条（横向滑动条，太多没人划到底）
const TODAY_LIMIT: i64 = 24;
/// "那年今日"最多展示几个年份
const ON_THIS_DAY_MAX_YEARS: i64 = 5;
/// "那年今日"每年最多返回多少条缩略图（总数另给 total）
const ON_THIS_DAY_PER_YEAR: i64 = 9;
/// 新入库横幅最多列几个来源目录
const INGEST_TOP_SOURCES: usize = 3;

/// 首页聚合服务：今天/最近、那年今日、新入库横幅、合集与自动合集入口。
pub struct HomeService {
    media_repo: MediaRepository,
    post_repo: PostRepository,
    post_service: Arc<PostService>,
    collection_service: Arc<CollectionService>,
    auto_collection_service: Arc<AutoCollectionService>,
}

impl HomeService {
    pub fn new(
        media_repo: MediaRepository,
        post_repo: PostRepository,
        post_service: Arc<PostService>,
        collection_service: Arc<CollectionService>,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            media_repo,
            post_repo,
            post_service,
            collection_service,
            auto_collection_service,
        }
    }

    /// viewer：这台设备隐藏过的媒体不出现在首页各处（今天/最近、那年今日、合集、横幅）。
    pub async fn overview(&self, viewer: Option<&str>) -> Result<HomeOverview, AppError> {
        let _timing_step = crate::timing::Step::new("service::home::overview");
        let now = Local::now();
        let today_md = format!("{:02}-{:02}", now.month(), now.day());
        let today_year = now.year() as i64;
        let today_date = format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day());
        // 新入库横幅：入库时间落在服务器本地"今天 00:00 ~ 明天 00:00"的媒体
        let start = local_midnight(now.date_naive()).unwrap_or_else(|| now.timestamp());
        let end = now
            .date_naive()
            .checked_add_days(Days::new(1))
            .and_then(local_midnight)
            .unwrap_or(start + 24 * 3600);

        // 彼此独立的查询并行执行，避免首页聚合串行等待多个 SQLite 往返。
        let today_fut = async {
            // --- 今天 / 最近 ---
            let today_rows = self
                .media_repo
                .list_by_local_day(&today_md, today_year, TODAY_LIMIT, viewer)
                .await?;
            if !today_rows.is_empty() {
                return Ok::<_, AppError>(TodaySection {
                    mode: "today".to_string(),
                    date: Some(today_date.clone()),
                    items: today_rows.into_iter().map(MediaItem::from).collect(),
                });
            }
            // 今天还没拍东西：退到最近有内容的那一天，入口标题显示"最近"
            if let Some(latest) = self.media_repo.latest(viewer).await? {
                let md = latest.taken_local_md.clone().unwrap_or_default();
                let year = latest.taken_local_year.unwrap_or(0);
                let rows = self
                    .media_repo
                    .list_by_local_day(&md, year, TODAY_LIMIT, viewer)
                    .await?;
                return Ok(TodaySection {
                    mode: "recent".to_string(),
                    date: Some(format!("{year:04}-{md}")),
                    items: rows.into_iter().map(MediaItem::from).collect(),
                });
            }
            Ok(TodaySection {
                mode: "empty".to_string(),
                date: None,
                items: Vec::new(),
            })
        };
        // --- 那年今日 ---
        // 媒体按 taken_at 的本地月日匹配往年；帖子按 published_at 的本地月日匹配往年。
        let media_years_fut = async {
            self.media_repo
                .on_this_day_years(&today_md, today_year, ON_THIS_DAY_MAX_YEARS, viewer)
                .await
                .map_err(AppError::from)
        };
        let post_years_fut = async {
            self.post_repo
                .post_years_on_md(&today_md, today_year, ON_THIS_DAY_MAX_YEARS)
                .await
                .map_err(AppError::from)
        };
        let ingest_fut = async {
            let paths = self
                .media_repo
                .paths_created_between(start, end, viewer)
                .await?;
            Ok::<_, AppError>(build_ingest_banner(&paths))
        };
        let collections_fut = self.collection_service.list_summaries(viewer);
        // --- 自动合集：同月同地点 / 事件簇 ---
        let auto_collections_fut = self
            .auto_collection_service
            .list_for_viewer(viewer, Utc::now().timestamp());

        let (today, media_year_rows, post_year_rows, ingest, collections, auto_collections) = tokio::try_join!(
            today_fut,
            media_years_fut,
            post_years_fut,
            ingest_fut,
            collections_fut,
            auto_collections_fut,
        )?;

        // 两个来源的年份取并集（某年只有帖子没有媒体也要出现），按年份倒序，最多 ON_THIS_DAY_MAX_YEARS 年。
        let media_years: HashMap<i64, i64> = media_year_rows.into_iter().collect();
        let post_years: HashMap<i64, i64> = post_year_rows.into_iter().collect();
        let mut years: Vec<i64> = media_years
            .keys()
            .chain(post_years.keys())
            .copied()
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        years.truncate(ON_THIS_DAY_MAX_YEARS as usize);

        // 每年两组查询彼此独立：并行拉取，最后按年份倒序装回结果。
        let mut slots: Vec<Option<OnThisDayGroup>> = vec![None; years.len()];
        let mut set = tokio::task::JoinSet::new();
        for (idx, year) in years.into_iter().enumerate() {
            let media_repo = self.media_repo.clone();
            let post_service = self.post_service.clone();
            let md = today_md.clone();
            let viewer = viewer.map(str::to_string);
            let total = media_years.get(&year).copied().unwrap_or(0)
                + post_years.get(&year).copied().unwrap_or(0);
            set.spawn(async move {
                let rows = media_repo
                    .list_by_local_day(&md, year, ON_THIS_DAY_PER_YEAR, viewer.as_deref())
                    .await?;
                let (posts, _post_total) = post_service
                    .on_this_day_posts(
                        &md,
                        year,
                        crate::service::post::ON_THIS_DAY_POSTS_PER_YEAR,
                        viewer.as_deref(),
                    )
                    .await?;
                Ok::<_, AppError>((
                    idx,
                    OnThisDayGroup {
                        year,
                        total,
                        items: rows.into_iter().map(MediaItem::from).collect(),
                        posts,
                    },
                ))
            });
        }
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok((idx, group))) => slots[idx] = Some(group),
                Ok(Err(err)) => return Err(err),
                Err(join_err) => {
                    return Err(AppError::Internal(anyhow::anyhow!(
                        "那年今日查询任务异常终止：{join_err}"
                    )));
                }
            }
        }
        let on_this_day: Vec<OnThisDayGroup> = slots.into_iter().flatten().collect();

        Ok(HomeOverview {
            today,
            on_this_day,
            ingest,
            today_date,
            collections,
            auto_collections,
        })
    }
}

fn local_midnight(date: NaiveDate) -> Option<i64> {
    date.and_hms_opt(0, 0, 0)?
        .and_local_timezone(Local)
        .single()
        .map(|dt| dt.timestamp())
}

/// 把今天入库的文件路径按所在目录分组，生成横幅数据。
/// 例：路径 "2024/旅行/a.jpg" → 目录 "2024/旅行"；直接在媒体目录根下的文件 → "根目录"。
pub fn build_ingest_banner(paths: &[String]) -> IngestBanner {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    for path in paths {
        let dir = match path.rsplit_once('/') {
            Some((dir, _)) => dir,
            None => "根目录",
        };
        *counts.entry(dir).or_insert(0) += 1;
    }
    let mut sources: Vec<IngestSource> = counts
        .into_iter()
        .map(|(name, count)| IngestSource {
            name: name.to_string(),
            count,
        })
        .collect();
    // 条数多的在前；条数相同按目录名排序，保证输出稳定
    sources.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    sources.truncate(INGEST_TOP_SOURCES);
    IngestBanner {
        count: paths.len() as i64,
        sources,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingest_banner_groups_by_directory() {
        let paths: Vec<String> = [
            "2024/旅行/a.jpg",
            "2024/旅行/b.jpg",
            "2024/旅行/c.jpg",
            "home/d.jpg",
            "root.jpg",
            "root2.jpg",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let banner = build_ingest_banner(&paths);
        assert_eq!(banner.count, 6);
        assert_eq!(banner.sources[0].name, "2024/旅行");
        assert_eq!(banner.sources[0].count, 3);
        // 排序：条数多的在前；"home" 只有 1 张排最后
        assert_eq!(banner.sources[1].name, "根目录");
        assert_eq!(banner.sources[1].count, 2);
        assert_eq!(banner.sources[2].name, "home");
        assert_eq!(banner.sources[2].count, 1);
    }

    #[test]
    fn ingest_banner_keeps_top_three_sources() {
        let paths: Vec<String> = ["a/1.jpg", "b/2.jpg", "c/3.jpg", "d/4.jpg"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let banner = build_ingest_banner(&paths);
        assert_eq!(banner.count, 4, "count 是总数，不是列出的来源条数之和");
        assert_eq!(banner.sources.len(), 3);
    }

    #[test]
    fn ingest_banner_empty() {
        let banner = build_ingest_banner(&[]);
        assert_eq!(banner.count, 0);
        assert!(banner.sources.is_empty());
    }
}
