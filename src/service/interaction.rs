//! 家庭互动服务：帖子/媒体评论、表情回应与家庭片单。

use std::collections::HashSet;
use std::sync::Arc;

use crate::error::AppError;
use crate::models::{
    FamilyComment, FamilyPick, InteractionSummary, MediaItem, PickToggleResponse, ReactionCount,
};
use crate::repository::hidden::HiddenRepository;
use crate::repository::interaction::InteractionRepository;
use crate::repository::media::MediaRepository;
use crate::repository::post::PostRepository;
use crate::service::hidden::validate_viewer_id;

/// 允许的回应表情。
pub const EMOJIS: &[&str] = &["❤️", "😂", "👍", "😮", "🎉", "👏"];

pub struct InteractionService {
    repo: InteractionRepository,
    media_repo: MediaRepository,
    post_repo: PostRepository,
    hidden_repo: HiddenRepository,
}

impl InteractionService {
    pub fn new(
        repo: InteractionRepository,
        media_repo: MediaRepository,
        post_repo: PostRepository,
        hidden_repo: HiddenRepository,
    ) -> Self {
        Self {
            repo,
            media_repo,
            post_repo,
            hidden_repo,
        }
    }

    async fn hidden_ids(&self, viewer: Option<&str>) -> Result<HashSet<i64>, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::hidden_ids");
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

    async fn validate_target(
        &self,
        target_type: &str,
        target_id: i64,
        viewer: Option<&str>,
    ) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::validate_target");
        match target_type {
            "post" => {
                let post = self
                    .post_repo
                    .get(target_id)
                    .await?
                    .ok_or(AppError::NotFound)?;
                if post.status != "published" {
                    return Err(AppError::NotFound);
                }
                Ok(())
            }
            "media" => {
                if self.media_repo.get_by_id(target_id).await?.is_none() {
                    return Err(AppError::NotFound);
                }
                if let Some(v) = viewer
                    && self.hidden_repo.is_hidden(v, target_id).await?
                {
                    return Err(AppError::NotFound);
                }
                Ok(())
            }
            _ => Err(AppError::BadRequest(
                "target_type 只能是 post 或 media".to_string(),
            )),
        }
    }

    pub async fn summary(
        &self,
        target_type: &str,
        target_id: i64,
        viewer: Option<&str>,
    ) -> Result<InteractionSummary, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::summary");
        self.validate_target(target_type, target_id, viewer).await?;
        let comments = self.repo.list_comments(target_type, target_id).await?;
        let reactions: Vec<ReactionCount> = self
            .repo
            .reaction_counts(target_type, target_id)
            .await?
            .into_iter()
            .map(|(emoji, count)| ReactionCount { emoji, count })
            .collect();
        let my_reactions = match viewer {
            Some(v) => self.repo.my_reactions(target_type, target_id, v).await?,
            None => Vec::new(),
        };
        Ok(InteractionSummary {
            comments,
            reactions,
            my_reactions,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn add_comment(
        &self,
        target_type: &str,
        target_id: i64,
        author: &str,
        body: &str,
        now: i64,
        viewer: Option<&str>,
    ) -> Result<FamilyComment, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::add_comment");
        self.validate_target(target_type, target_id, viewer).await?;
        let author = author.trim();
        let author = if author.is_empty() { "家人" } else { author };
        if author.chars().count() > 30 {
            return Err(AppError::BadRequest("昵称最多 30 个字".to_string()));
        }
        let body = body.trim();
        if body.is_empty() {
            return Err(AppError::BadRequest("评论内容不能为空".to_string()));
        }
        if body.chars().count() > 500 {
            return Err(AppError::BadRequest("评论最多 500 个字".to_string()));
        }
        let comment = self
            .repo
            .add_comment(target_type, target_id, author, body, now)
            .await?;
        tracing::info!(
            target_type,
            target_id,
            comment_id = comment.id,
            author = %comment.author,
            "新增家庭评论"
        );
        Ok(comment)
    }

    pub async fn toggle_reaction(
        &self,
        target_type: &str,
        target_id: i64,
        emoji: &str,
        viewer_raw: &str,
        now: i64,
    ) -> Result<InteractionSummary, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::toggle_reaction");
        let viewer = validate_viewer_id(viewer_raw)?;
        self.validate_target(target_type, target_id, Some(&viewer))
            .await?;
        if !EMOJIS.contains(&emoji) {
            return Err(AppError::BadRequest("不支持的表情回应".to_string()));
        }
        let added = self
            .repo
            .toggle_reaction(target_type, target_id, emoji, &viewer, now)
            .await?;
        tracing::info!(target_type, target_id, emoji, added, "切换家庭回应");
        self.summary(target_type, target_id, Some(&viewer)).await
    }

    pub async fn picks(&self, viewer: Option<&str>) -> Result<Vec<FamilyPick>, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::picks");
        let hidden = self.hidden_ids(viewer).await?;
        let rows = self.repo.list_picks().await?;
        Ok(rows
            .into_iter()
            .filter(|(row, _, _)| !hidden.contains(&row.id))
            .map(|(row, added_by, created_at)| FamilyPick {
                media: MediaItem::from(row),
                added_by,
                created_at,
            })
            .collect())
    }

    pub async fn toggle_pick(
        &self,
        media_id: i64,
        viewer_raw: &str,
        now: i64,
    ) -> Result<PickToggleResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::toggle_pick");
        let viewer = validate_viewer_id(viewer_raw)?;
        if self.media_repo.get_by_id(media_id).await?.is_none()
            || self.hidden_repo.is_hidden(&viewer, media_id).await?
        {
            return Err(AppError::NotFound);
        }
        let Some((picked, count)) = self.repo.toggle_pick(media_id, &viewer, now).await? else {
            return Err(AppError::NotFound);
        };
        tracing::info!(media_id, picked, count, "切换家庭片单");
        Ok(PickToggleResponse {
            picked,
            count: count as usize,
        })
    }
}

/// 供测试/文档使用：`Arc` 包装后放进 `Services` 的辅助类型别名。
pub type SharedInteractionService = Arc<InteractionService>;

impl InteractionService {
    /// 家庭动态：最近评论 / 回应 / 加入片单，按时间倒序合并。
    /// 过滤回收站、未发布帖子以及该设备隐藏的媒体。
    pub async fn activity(
        &self,
        viewer: Option<&str>,
        limit: i64,
    ) -> Result<Vec<crate::models::FamilyActivityItem>, AppError> {
        let _timing_step = crate::timing::Step::new("service::interaction::activity");
        use crate::models::FamilyActivityItem;
        let per_source = limit.clamp(1, 50);
        let hidden = self.hidden_ids(viewer).await?;
        let mut items: Vec<FamilyActivityItem> = Vec::new();

        // 媒体目标解析缓存：id -> Option<(MediaItem, media_kind)>
        let mut media_cache: std::collections::HashMap<i64, Option<(MediaItem, String)>> =
            std::collections::HashMap::new();
        async fn resolve_media(
            svc: &InteractionService,
            media_id: i64,
            hidden: &HashSet<i64>,
            cache: &mut std::collections::HashMap<i64, Option<(MediaItem, String)>>,
        ) -> Result<Option<(MediaItem, String)>, AppError> {
            let _timing_step = crate::timing::Step::new("service::interaction::resolve_media");
            if let Some(hit) = cache.get(&media_id) {
                return Ok(hit.clone());
            }
            let resolved = if hidden.contains(&media_id) {
                None
            } else {
                svc.media_repo.get_by_id(media_id).await?.map(|r| {
                    let kind = r.kind.clone();
                    (MediaItem::from(r), kind)
                })
            };
            cache.insert(media_id, resolved.clone());
            Ok(resolved)
        }

        // 评论
        for c in self.repo.recent_comments(per_source).await? {
            if c.target_type == "media" {
                let Some((m, kind)) =
                    resolve_media(self, c.target_id, &hidden, &mut media_cache).await?
                else {
                    continue;
                };
                items.push(FamilyActivityItem {
                    kind: "comment".into(),
                    target_type: c.target_type,
                    target_id: c.target_id,
                    actor: c.author,
                    body: Some(c.body),
                    emoji: None,
                    created_at: c.created_at,
                    media_id: Some(m.id),
                    media_kind: Some(kind),
                    thumb_url: m.thumb_url,
                    view_url: Some(m.view_url),
                    view_state: Some(m.view_state),
                    target_title: None,
                });
            } else if c.target_type == "post" {
                let Some(post) = self.post_repo.get(c.target_id).await? else {
                    continue;
                };
                if post.status != "published" {
                    continue;
                }
                let mut preview: Option<(MediaItem, String)> = None;
                if let Some(cover) = post.cover_media_id
                    && let Some(m) = resolve_media(self, cover, &hidden, &mut media_cache).await?
                {
                    preview = Some(m);
                }
                items.push(FamilyActivityItem {
                    kind: "comment".into(),
                    target_type: c.target_type,
                    target_id: c.target_id,
                    actor: c.author,
                    body: Some(c.body),
                    emoji: None,
                    created_at: c.created_at,
                    media_id: preview.as_ref().map(|(m, _)| m.id),
                    media_kind: preview.as_ref().map(|(_, k)| k.clone()),
                    thumb_url: preview.as_ref().and_then(|(m, _)| m.thumb_url.clone()),
                    view_url: preview.as_ref().map(|(m, _)| m.view_url.clone()),
                    view_state: preview.as_ref().map(|(m, _)| m.view_state.clone()),
                    target_title: Some(if post.title.is_empty() {
                        "未命名帖子".into()
                    } else {
                        post.title
                    }),
                });
            }
        }

        // 表情回应
        for r in self.repo.recent_reactions(per_source).await? {
            if r.target_type == "media" {
                let Some((m, kind)) =
                    resolve_media(self, r.target_id, &hidden, &mut media_cache).await?
                else {
                    continue;
                };
                items.push(FamilyActivityItem {
                    kind: "reaction".into(),
                    target_type: r.target_type,
                    target_id: r.target_id,
                    actor: r.viewer_id,
                    body: None,
                    emoji: Some(r.emoji),
                    created_at: r.created_at,
                    media_id: Some(m.id),
                    media_kind: Some(kind),
                    thumb_url: m.thumb_url,
                    view_url: Some(m.view_url),
                    view_state: Some(m.view_state),
                    target_title: None,
                });
            } else if r.target_type == "post" {
                let Some(post) = self.post_repo.get(r.target_id).await? else {
                    continue;
                };
                if post.status != "published" {
                    continue;
                }
                let mut preview: Option<(MediaItem, String)> = None;
                if let Some(cover) = post.cover_media_id
                    && let Some(m) = resolve_media(self, cover, &hidden, &mut media_cache).await?
                {
                    preview = Some(m);
                }
                items.push(FamilyActivityItem {
                    kind: "reaction".into(),
                    target_type: r.target_type,
                    target_id: r.target_id,
                    actor: r.viewer_id,
                    body: None,
                    emoji: Some(r.emoji),
                    created_at: r.created_at,
                    media_id: preview.as_ref().map(|(m, _)| m.id),
                    media_kind: preview.as_ref().map(|(_, k)| k.clone()),
                    thumb_url: preview.as_ref().and_then(|(m, _)| m.thumb_url.clone()),
                    view_url: preview.as_ref().map(|(m, _)| m.view_url.clone()),
                    view_state: preview.as_ref().map(|(m, _)| m.view_state.clone()),
                    target_title: Some(if post.title.is_empty() {
                        "未命名帖子".into()
                    } else {
                        post.title
                    }),
                });
            }
        }

        // 加入片单
        for (row, added_by, created_at) in self.repo.recent_picks(per_source).await? {
            if hidden.contains(&row.id) {
                continue;
            }
            let kind = row.kind.clone();
            let m = MediaItem::from(row);
            items.push(FamilyActivityItem {
                kind: "pick".into(),
                target_type: "media".into(),
                target_id: m.id,
                actor: added_by,
                body: None,
                emoji: None,
                created_at,
                media_id: Some(m.id),
                media_kind: Some(kind),
                thumb_url: m.thumb_url,
                view_url: Some(m.view_url),
                view_state: Some(m.view_state),
                target_title: None,
            });
        }

        items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        items.truncate(limit.clamp(1, 100) as usize);
        Ok(items)
    }
}
