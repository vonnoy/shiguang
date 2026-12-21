//! 客厅 TV 模式片单：按来源混排那年今日、精选、合集与最近媒体。

use std::collections::HashSet;

use chrono::{Datelike, Local};

use crate::error::AppError;
use crate::models::{MediaItem, MediaRow, TvItem, TvPlaylist};
use crate::repository::StreamFilter;
use crate::repository::collection::CollectionRepository;
use crate::repository::media::MediaRepository;
use crate::repository::post::PostRepository;

pub const TV_MAX_ITEMS: usize = 80;
pub const TV_SOURCES: &[&str] = &["auto", "on_this_day", "featured", "collections"];

fn push_item(
    items: &mut Vec<TvItem>,
    seen: &mut HashSet<i64>,
    row: MediaRow,
    caption: String,
    source: &str,
) {
    if seen.insert(row.id) {
        items.push(TvItem {
            media: MediaItem::from(row),
            caption,
            source: source.to_string(),
        });
    }
}

/// 客厅电视模式片单服务。
pub struct TvService {
    media_repo: MediaRepository,
    post_repo: PostRepository,
    collection_repo: CollectionRepository,
}

impl TvService {
    pub fn new(
        media_repo: MediaRepository,
        post_repo: PostRepository,
        collection_repo: CollectionRepository,
    ) -> Self {
        Self {
            media_repo,
            post_repo,
            collection_repo,
        }
    }

    async fn add_on_this_day(
        &self,
        viewer: Option<&str>,
        items: &mut Vec<TvItem>,
        seen: &mut HashSet<i64>,
    ) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::tv::add_on_this_day");
        let now = Local::now();
        let today_md = format!("{:02}-{:02}", now.month(), now.day());
        let today_year = now.year() as i64;
        let years = self
            .media_repo
            .on_this_day_years(&today_md, today_year, 5, viewer)
            .await?;
        for (year, _) in years {
            let rows = self
                .media_repo
                .list_by_local_day(&today_md, year, 12, viewer)
                .await?;
            let caption = format!("那年今日 · {year}年");
            for row in rows {
                push_item(items, seen, row, caption.clone(), "on_this_day");
            }
        }
        Ok(())
    }

    async fn add_featured(
        &self,
        items: &mut Vec<TvItem>,
        seen: &mut HashSet<i64>,
    ) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::tv::add_featured");
        let posts = self.post_repo.list_published_featured(6).await?;
        for p in posts {
            let caption = if p.title.is_empty() {
                "精选".to_string()
            } else {
                format!("精选 · {}", p.title)
            };
            let rows = self.post_repo.media_rows_for_post(p.id).await?;
            for row in rows {
                push_item(items, seen, row, caption.clone(), "featured");
            }
        }
        Ok(())
    }

    async fn add_collections(
        &self,
        viewer: Option<&str>,
        items: &mut Vec<TvItem>,
        seen: &mut HashSet<i64>,
    ) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::tv::add_collections");
        let aggs = self.collection_repo.list_aggregates(viewer).await?;
        for agg in aggs.into_iter().take(6) {
            let rows = self
                .collection_repo
                .list_media_page_for_tag(agg.tag_id, None, 8, true, viewer)
                .await?;
            for row in rows {
                push_item(items, seen, row, agg.value.clone(), "collection");
            }
        }
        Ok(())
    }

    async fn add_latest(
        &self,
        viewer: Option<&str>,
        items: &mut Vec<TvItem>,
        seen: &mut HashSet<i64>,
        limit: i64,
    ) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::tv::add_latest");
        let rows = self
            .media_repo
            .list_stream(StreamFilter::None, true, limit, viewer)
            .await?;
        for row in rows {
            push_item(items, seen, row, "最近".to_string(), "latest");
        }
        Ok(())
    }

    /// 生成 TV 片单。source ∈ auto / on_this_day / featured / collections。
    pub async fn playlist(
        &self,
        source: &str,
        viewer: Option<&str>,
        now: i64,
    ) -> Result<TvPlaylist, AppError> {
        let _timing_step = crate::timing::Step::new("service::tv::playlist");
        if !TV_SOURCES.contains(&source) {
            return Err(AppError::BadRequest(format!(
                "source 只能是 {} 之一，收到 {source}",
                TV_SOURCES.join(" / ")
            )));
        }
        let mut items: Vec<TvItem> = Vec::new();
        let mut seen: HashSet<i64> = HashSet::new();
        match source {
            "on_this_day" => self.add_on_this_day(viewer, &mut items, &mut seen).await?,
            "featured" => self.add_featured(&mut items, &mut seen).await?,
            "collections" => self.add_collections(viewer, &mut items, &mut seen).await?,
            _ => {
                self.add_on_this_day(viewer, &mut items, &mut seen).await?;
                self.add_featured(&mut items, &mut seen).await?;
                self.add_collections(viewer, &mut items, &mut seen).await?;
                // 混排内容太少时用最近的照片补足，避免电视屏保只有一两张来回放
                if items.len() < 12 {
                    self.add_latest(viewer, &mut items, &mut seen, 40).await?;
                }
            }
        }
        // 指定来源为空时也补最近照片；auto 模式永远补足到有内容
        if items.is_empty() {
            self.add_latest(viewer, &mut items, &mut seen, 40).await?;
        }
        items.truncate(TV_MAX_ITEMS);
        Ok(TvPlaylist {
            items,
            generated_at: now,
        })
    }
}
