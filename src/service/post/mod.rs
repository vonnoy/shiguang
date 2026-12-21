//! 帖子与混合流：草稿/发布/精选，媒体与帖子按时间归并分页（feed）与后台编辑（admin）在子模块。

mod admin;
mod feed;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Local};

use crate::error::AppError;
use crate::models::PostRef;
use crate::repository::collection::CollectionRepository;
use crate::repository::hidden::HiddenRepository;
use crate::repository::media::MediaRepository;
use crate::repository::post::PostRepository;
use crate::repository::tag::TagRepository;

/// 精选帖复现周期：每 3 天刷新一次排序时间（验收标准是"三天后新内容涌入仍靠前"）。
pub const FEATURED_PERIOD_SECS: i64 = 3 * 24 * 3600;
pub const MAX_TITLE_CHARS: usize = 100;
pub const MAX_BODY_CHARS: usize = 10_000;
pub const EXCERPT_CHARS: usize = 90;
pub const FEED_DEFAULT_LIMIT: i64 = 30;
pub const FEED_MAX_LIMIT: i64 = 100;
/// "那年今日"每年最多列几篇帖子
pub const ON_THIS_DAY_POSTS_PER_YEAR: i64 = 3;

/// 精选帖的有效排序时间（和 repository::post::list_posts_stream 里的 SQL CASE 完全一致）。
pub fn effective_sort_ts(published_at: i64, featured: bool, now: i64) -> i64 {
    if !featured || now <= published_at {
        return published_at;
    }
    let cycles = (now - published_at) / FEATURED_PERIOD_SECS;
    published_at + cycles * FEATURED_PERIOD_SECS
}

/// 正文摘要：空白压缩成单个空格，截前 90 字，超长加省略号。
pub fn excerpt_of(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    let head: String = chars.by_ref().take(EXCERPT_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 时间戳 → 本地 (月-日 "MM-DD", 年)，给"那年今日"匹配帖子用。
fn local_md_year(ts: i64) -> (String, i64) {
    match chrono::DateTime::from_timestamp(ts, 0) {
        Some(utc) => {
            let local = utc.with_timezone(&Local);
            (
                format!("{:02}-{:02}", local.month(), local.day()),
                local.year() as i64,
            )
        }
        None => ("01-01".to_string(), 1970),
    }
}

pub fn encode_feed_cursor(kind: char, ts: i64, id: i64) -> String {
    format!("{kind}:{ts}:{id}")
}

pub fn decode_feed_cursor(raw: &str) -> Result<Option<(char, i64, i64)>, AppError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let bad = || AppError::BadRequest("cursor 格式不对".to_string());
    let mut parts = raw.split(':');
    let kind = parts.next().ok_or_else(bad)?;
    let ts: i64 = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    let id: i64 = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    if parts.next().is_some() {
        return Err(bad());
    }
    match kind {
        "m" => Ok(Some(('m', ts, id))),
        "p" => Ok(Some(('p', ts, id))),
        _ => Err(bad()),
    }
}

/// 帖子服务：帖子详情、混合流归并分页、那年今日、后台草稿/发布。
pub struct PostService {
    pub(super) post_repo: PostRepository,
    pub(super) media_repo: MediaRepository,
    pub(super) hidden_repo: HiddenRepository,
    pub(super) tag_repo: TagRepository,
    pub(super) collection_repo: CollectionRepository,
}

impl PostService {
    pub fn new(
        post_repo: PostRepository,
        media_repo: MediaRepository,
        hidden_repo: HiddenRepository,
        tag_repo: TagRepository,
        collection_repo: CollectionRepository,
    ) -> Self {
        Self {
            post_repo,
            media_repo,
            hidden_repo,
            tag_repo,
            collection_repo,
        }
    }

    /// 这台设备隐藏过的媒体 id 集合（viewer 为空返回空集合）。
    pub(super) async fn hidden_ids(&self, viewer: Option<&str>) -> Result<HashSet<i64>, AppError> {
        match viewer {
            Some(v) => Ok(self
                .hidden_repo
                .list_hidden_ids(v)
                .await?
                .into_iter()
                .collect()),
            None => Ok(HashSet::new()),
        }
    }

    pub async fn refs_for_media(&self, media_id: i64) -> Result<Vec<PostRef>, AppError> {
        let rows = self.post_repo.post_refs_for_media(media_id).await?;
        Ok(rows
            .into_iter()
            .map(|(id, title)| PostRef { id, title })
            .collect())
    }

    async fn refs_for_media_ids(
        &self,
        media_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<PostRef>>, AppError> {
        let rows = self.post_repo.post_refs_for_media_ids(media_ids).await?;
        let mut map: HashMap<i64, Vec<PostRef>> = HashMap::new();
        for (media_id, id, title) in rows {
            map.entry(media_id).or_default().push(PostRef { id, title });
        }
        Ok(map)
    }
}
