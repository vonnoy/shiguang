//! 帖子浏览侧：卡片组装、详情、混合流归并分页、那年今日与搜索。

use super::*;
use crate::models::{FeedItem, FeedMedia, MediaItem, PostCard, PostDetail};
use crate::repository::StreamFilter;
use crate::repository::post::{PostFeedRow, PostRow};

impl PostService {
    /// 把帖子行批量组装成卡片（封面、媒体数、摘要）。pairs 是 (帖子行, 有效排序时间)。
    /// viewer：这台设备隐藏过的媒体不计入数量、也不作为封面（封面回退到第一张未隐藏媒体）。
    async fn build_post_cards(
        &self,
        pairs: &[(PostRow, i64)],
        viewer: Option<&str>,
    ) -> Result<Vec<PostCard>, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::build_post_cards");
        if pairs.is_empty() {
            return Ok(Vec::new());
        }
        let post_ids: Vec<i64> = pairs.iter().map(|(p, _)| p.id).collect();
        let hidden = self.hidden_ids(viewer).await?;

        // 每篇帖子的可见媒体：按帖子内顺序，第一张兜底当封面；同时统计可见数量
        let mut first_media: HashMap<i64, i64> = HashMap::new();
        let mut counts: HashMap<i64, i64> = HashMap::new();
        let mut all_media_ids: Vec<i64> = Vec::new();
        for (pid, mid) in self.post_repo.media_ids_by_post(&post_ids).await? {
            if hidden.contains(&mid) {
                continue;
            }
            first_media.entry(pid).or_insert(mid);
            *counts.entry(pid).or_insert(0) += 1;
        }
        for (p, _) in pairs {
            if let Some(c) = p.cover_media_id
                && !hidden.contains(&c)
            {
                all_media_ids.push(c);
            }
            if let Some(f) = first_media.get(&p.id) {
                all_media_ids.push(*f);
            }
        }
        all_media_ids.sort_unstable();
        all_media_ids.dedup();
        let media_map: HashMap<i64, MediaItem> = self
            .collection_repo
            .list_media_by_ids(&all_media_ids)
            .await?
            .into_iter()
            .filter(|r| !hidden.contains(&r.id))
            .map(|r| {
                let item = MediaItem::from(r);
                (item.id, item)
            })
            .collect();

        let mut out = Vec::with_capacity(pairs.len());
        for (p, sort_ts) in pairs {
            let cover_id = p
                .cover_media_id
                .filter(|c| media_map.contains_key(c))
                .or_else(|| {
                    first_media
                        .get(&p.id)
                        .copied()
                        .filter(|c| media_map.contains_key(c))
                });
            out.push(PostCard {
                id: p.id,
                title: p.title.clone(),
                excerpt: excerpt_of(&p.body),
                cover: cover_id.and_then(|c| media_map.get(&c).cloned()),
                media_count: counts.get(&p.id).copied().unwrap_or(0),
                taken_from: p.taken_from,
                taken_to: p.taken_to,
                published_at: p.published_at.unwrap_or(0),
                featured: p.featured != 0,
                sort_ts: *sort_ts,
            });
        }
        Ok(out)
    }

    /// 浏览者帖子详情：只有已发布的能看，草稿返回 404。按 viewer 剔除被这台设备隐藏的媒体。
    pub async fn viewer_detail(
        &self,
        id: i64,
        viewer: Option<&str>,
    ) -> Result<PostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::viewer_detail");
        let row = self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        if row.status != "published" || row.published_at.is_none() {
            return Err(AppError::NotFound);
        }
        let hidden = self.hidden_ids(viewer).await?;
        let media = self
            .post_repo
            .media_rows_for_post(id)
            .await?
            .into_iter()
            .filter(|r| !hidden.contains(&r.id))
            .map(MediaItem::from)
            .collect();
        Ok(PostDetail {
            id: row.id,
            title: row.title,
            body: row.body,
            published_at: row.published_at.unwrap_or(0),
            featured: row.featured != 0,
            cover_media_id: row.cover_media_id.filter(|c| !hidden.contains(c)),
            taken_from: row.taken_from,
            taken_to: row.taken_to,
            media,
        })
    }

    /// "那年今日"里某年的帖子（按 published_at 的本地月日匹配往年）。返回 (卡片, 总条数)。
    pub async fn on_this_day_posts(
        &self,
        md: &str,
        year: i64,
        limit: i64,
        viewer: Option<&str>,
    ) -> Result<(Vec<PostCard>, i64), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::on_this_day_posts");
        let rows = self
            .post_repo
            .list_published_by_local_day(md, year, limit)
            .await?;
        let pairs: Vec<(PostRow, i64)> = rows
            .iter()
            .map(|r| (r.clone(), r.published_at.unwrap_or(0)))
            .collect();
        let cards = self.build_post_cards(&pairs, viewer).await?;
        let total = self
            .post_repo
            .count_published_by_local_day(md, year)
            .await?;
        Ok((cards, total))
    }

    /// 把两路已各自排好序（同方向）的结果归并成一页。两路各自最多取了 limit+1 条，多取的那一条用来判断还有没有下一页。
    async fn merge_streams(
        &self,
        media_rows: Vec<crate::models::MediaRow>,
        post_rows: Vec<PostFeedRow>,
        limit: i64,
        desc: bool,
        viewer: Option<&str>,
    ) -> Result<(Vec<FeedItem>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::merge_streams");
        let post_pairs: Vec<(PostRow, i64)> = post_rows
            .iter()
            .map(|r| (r.post.clone(), r.sort_ts))
            .collect();
        let cards = self.build_post_cards(&post_pairs, viewer).await?;

        let media_ids: Vec<i64> = media_rows.iter().map(|r| r.id).collect();
        let mut refs = self.refs_for_media_ids(&media_ids).await?;

        struct Picked {
            kind: char,
            ts: i64,
            id: i64,
            item: FeedItem,
        }

        let want = limit as usize + 1;
        let mut picked: Vec<Picked> = Vec::with_capacity(want);
        let mut mi = 0usize;
        let mut pi = 0usize;
        while picked.len() < want && (mi < media_rows.len() || pi < cards.len()) {
            // 取哪一路的下一个：比较 (时间, 并列名次, id)。媒体 rank=1，帖子 rank=0。
            let take_media = match (media_rows.get(mi), post_rows.get(pi)) {
                (Some(m), Some(p)) => {
                    let km = (m.taken_at, 1i8, m.id);
                    let kp = (p.sort_ts, 0i8, p.post.id);
                    if desc { km >= kp } else { km <= kp }
                }
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            if take_media {
                let m = &media_rows[mi];
                let posts = refs.remove(&m.id).unwrap_or_default();
                picked.push(Picked {
                    kind: 'm',
                    ts: m.taken_at,
                    id: m.id,
                    item: FeedItem::Media(FeedMedia {
                        item: MediaItem::from(m.clone()),
                        posts,
                    }),
                });
                mi += 1;
            } else {
                let p = &post_rows[pi];
                picked.push(Picked {
                    kind: 'p',
                    ts: p.sort_ts,
                    id: p.post.id,
                    item: FeedItem::Post(cards[pi].clone()),
                });
                pi += 1;
            }
        }

        let has_more = picked.len() > limit as usize;
        if has_more {
            picked.truncate(limit as usize);
        }
        // 只有确实还有下一页时才给 next_cursor；最后一页必须是 null
        let next_cursor = if has_more {
            picked
                .last()
                .map(|e| encode_feed_cursor(e.kind, e.ts, e.id))
        } else {
            None
        };
        Ok((picked.into_iter().map(|e| e.item).collect(), next_cursor))
    }

    /// 按给定过滤条件取两路并归并（feed 和锚点定位共用）。
    async fn feed_with_filters(
        &self,
        media_filter: StreamFilter,
        post_filter: StreamFilter,
        limit: i64,
        desc: bool,
        now: i64,
        exclude_viewer: Option<&str>,
    ) -> Result<(Vec<FeedItem>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::feed_with_filters");
        // 媒体路排除这台设备隐藏过的媒体（帖子路不动，帖子是整理者写的内容）
        let media_rows = self
            .media_repo
            .list_stream(media_filter, desc, limit + 1, exclude_viewer)
            .await?;
        let post_rows = self
            .post_repo
            .list_posts_stream(post_filter, desc, now, FEATURED_PERIOD_SECS, limit + 1)
            .await?;
        self.merge_streams(media_rows, post_rows, limit, desc, exclude_viewer)
            .await
    }

    /// 首页混合流。cursor 为上一页返回的 next_cursor；desc=true 最新在前。
    pub async fn feed(
        &self,
        cursor: Option<&str>,
        limit: i64,
        desc: bool,
        now: i64,
        exclude_viewer: Option<&str>,
    ) -> Result<(Vec<FeedItem>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::feed");
        if limit <= 0 {
            return Err(AppError::BadRequest("limit 必须大于 0".to_string()));
        }
        let limit = limit.min(FEED_MAX_LIMIT);
        let parsed = decode_feed_cursor(cursor.unwrap_or(""))?;

        // 游标属于哪一路，那一路按 (key, id) 继续；另一路按并列规则放宽或收紧：
        // 倒序时媒体排在帖子前面（同秒）→ 游标是媒体时帖子取 <=，游标是帖子时媒体取 <。
        // 正序时反过来：帖子排在媒体前面 → 游标是媒体时帖子取 >，游标是帖子时媒体取 >=。
        let (media_filter, post_filter) = match (desc, parsed) {
            (_, None) => (StreamFilter::None, StreamFilter::None),
            (true, Some(('m', ts, id))) => (
                StreamFilter::DescLt { ts, id: Some(id) },
                StreamFilter::DescLeTs(ts),
            ),
            (true, Some(('p', ts, id))) => (
                StreamFilter::DescLt { ts, id: None },
                StreamFilter::DescLt { ts, id: Some(id) },
            ),
            (false, Some(('m', ts, id))) => (
                StreamFilter::AscGt { ts, id: Some(id) },
                StreamFilter::AscGt { ts, id: None },
            ),
            (false, Some(('p', ts, id))) => (
                StreamFilter::AscGeTs(ts),
                StreamFilter::AscGt { ts, id: Some(id) },
            ),
            _ => return Err(AppError::BadRequest("cursor 格式不对".to_string())),
        };
        self.feed_with_filters(media_filter, post_filter, limit, desc, now, exclude_viewer)
            .await
    }

    /// 从某个时间点（Unix 秒）开始往更旧的方向取一页混合流（时间轴年/月跳转锚点用）。
    /// 媒体与帖子两路都取 ≤ ts 的内容。
    pub async fn feed_from_ts_anchor(
        &self,
        ts: i64,
        limit: i64,
        now: i64,
        exclude_viewer: Option<&str>,
    ) -> Result<(Vec<FeedItem>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::feed_from_ts_anchor");
        if limit <= 0 {
            return Err(AppError::BadRequest("limit 必须大于 0".to_string()));
        }
        let limit = limit.min(FEED_MAX_LIMIT);
        self.feed_with_filters(
            StreamFilter::DescLeTs(ts),
            StreamFilter::DescLeTs(ts),
            limit,
            true,
            now,
            exclude_viewer,
        )
        .await
    }

    /// 浏览者搜索已发布帖子（标题/正文），返回帖子卡片。
    /// like_pattern 是调用方转义好的 `%关键词%`。
    pub async fn search_published_cards(
        &self,
        like_pattern: &str,
        limit: i64,
        now: i64,
        viewer: Option<&str>,
    ) -> Result<Vec<PostCard>, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::search_published_cards");
        let rows = self.post_repo.search_published(like_pattern, limit).await?;
        let pairs: Vec<(PostRow, i64)> = rows
            .iter()
            .map(|r| {
                let published_at = r.published_at.unwrap_or(0);
                (
                    r.clone(),
                    effective_sort_ts(published_at, r.featured != 0, now),
                )
            })
            .collect();
        self.build_post_cards(&pairs, viewer).await
    }

    /// FTS5 搜索已发布帖子（结果结构同 search_published_cards）。
    pub async fn search_published_cards_fts(
        &self,
        match_query: &str,
        limit: i64,
        now: i64,
        viewer: Option<&str>,
    ) -> Result<Vec<PostCard>, AppError> {
        let _timing_step =
            crate::timing::Step::new("service::post::feed::search_published_cards_fts");
        let rows = self
            .post_repo
            .search_published_fts(match_query, limit)
            .await?;
        let pairs: Vec<(PostRow, i64)> = rows
            .iter()
            .map(|r| {
                let published_at = r.published_at.unwrap_or(0);
                (
                    r.clone(),
                    effective_sort_ts(published_at, r.featured != 0, now),
                )
            })
            .collect();
        self.build_post_cards(&pairs, viewer).await
    }

    /// 从某张媒体开始往更旧的方向取一页混合流（帖子详情里"点图回到时间轴对应位置"用）。
    /// 第一项保证就是这张媒体本身（同一秒的帖子按并列规则排在它后面）。
    pub async fn feed_from_media_anchor(
        &self,
        media_id: i64,
        limit: i64,
        now: i64,
        exclude_viewer: Option<&str>,
    ) -> Result<(Vec<FeedItem>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::feed::feed_from_media_anchor");
        if limit <= 0 {
            return Err(AppError::BadRequest("limit 必须大于 0".to_string()));
        }
        let limit = limit.min(FEED_MAX_LIMIT);
        let target = self
            .media_repo
            .get_by_id(media_id)
            .await?
            .ok_or(AppError::NotFound)?;
        // 这台设备已经隐藏了它 → 当作不存在
        if let Some(viewer) = exclude_viewer
            && self.hidden_repo.is_hidden(viewer, media_id).await?
        {
            return Err(AppError::NotFound);
        }
        let media_filter = StreamFilter::DescLe {
            ts: target.taken_at,
            id: target.id,
        };
        let post_filter = StreamFilter::DescLeTs(target.taken_at);
        self.feed_with_filters(media_filter, post_filter, limit, true, now, exclude_viewer)
            .await
    }
}
