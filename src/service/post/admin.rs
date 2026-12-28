//! 帖子后台编辑：草稿、保存、追加媒体、发布/撤回、删除。

use super::*;
use crate::models::{
    AddPostMediaRequest, AdminPostDetail, AdminPostSummary, CreatePostRequest, MediaItem,
    UpdatePostRequest,
};
use crate::utils::date::local_md_year;

pub(super) fn normalize_content(title: &str, body: &str) -> Result<(String, String), AppError> {
    let title = title.trim();
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::BadRequest(format!(
            "标题最多 {MAX_TITLE_CHARS} 字"
        )));
    }
    let body = body.trim_end();
    if body.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::BadRequest(format!(
            "正文最多 {MAX_BODY_CHARS} 字"
        )));
    }
    Ok((title.to_string(), body.to_string()))
}

impl PostService {
    // ---------- 后台 ----------

    /// 去重并保持顺序，校验每个 media id 都存在。
    async fn normalize_media_ids(&self, media_ids: &[i64]) -> Result<Vec<i64>, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::normalize_media_ids");
        let mut seen = HashSet::new();
        let ids: Vec<i64> = media_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();
        if !ids.is_empty() {
            let existing = self.tag_repo.existing_media_count(&ids).await? as usize;
            if existing != ids.len() {
                return Err(AppError::BadRequest(format!(
                    "有媒体不存在（提交 {} 张，实际存在 {existing} 张）",
                    ids.len()
                )));
            }
        }
        Ok(ids)
    }

    pub async fn admin_list(&self) -> Result<Vec<AdminPostSummary>, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_list");
        let rows = self.post_repo.list_all().await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        let counts: HashMap<i64, i64> = self
            .post_repo
            .counts_by_post(&ids)
            .await?
            .into_iter()
            .collect();
        let mut media_by_post: HashMap<i64, Vec<i64>> = HashMap::new();
        for (pid, mid) in self.post_repo.media_ids_by_post(&ids).await? {
            media_by_post.entry(pid).or_default().push(mid);
        }
        let mut needed: Vec<i64> = Vec::new();
        for r in &rows {
            if let Some(c) = r.cover_media_id {
                needed.push(c);
            }
            if let Some(first) = media_by_post.get(&r.id).and_then(|v| v.first()) {
                needed.push(*first);
            }
        }
        needed.sort_unstable();
        needed.dedup();
        let media_map: HashMap<i64, MediaItem> = self
            .collection_repo
            .list_media_by_ids(&needed)
            .await?
            .into_iter()
            .map(|r| {
                let item = MediaItem::from(r);
                (item.id, item)
            })
            .collect();

        Ok(rows
            .into_iter()
            .map(|r| {
                let mids = media_by_post.remove(&r.id).unwrap_or_default();
                let cover_id = r
                    .cover_media_id
                    .filter(|c| media_map.contains_key(c))
                    .or_else(|| mids.first().copied().filter(|c| media_map.contains_key(c)));
                AdminPostSummary {
                    id: r.id,
                    title: r.title,
                    status: r.status,
                    featured: r.featured != 0,
                    published_at: r.published_at,
                    updated_at: r.updated_at,
                    cover: cover_id.and_then(|c| media_map.get(&c).cloned()),
                    media_count: counts.get(&r.id).copied().unwrap_or(0),
                    media_ids: mids,
                    taken_from: r.taken_from,
                    taken_to: r.taken_to,
                }
            })
            .collect())
    }

    pub async fn admin_get(&self, id: i64) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_get");
        let row = self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        let media = self
            .post_repo
            .media_rows_for_post(id)
            .await?
            .into_iter()
            .map(MediaItem::from)
            .collect();
        Ok(AdminPostDetail {
            id: row.id,
            title: row.title,
            body: row.body,
            status: row.status,
            featured: row.featured != 0,
            published_at: row.published_at,
            cover_media_id: row.cover_media_id,
            taken_from: row.taken_from,
            taken_to: row.taken_to,
            media,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    /// 保存的核心：校验媒体、算拍摄范围、封面兜底，然后一个事务里替换媒体顺序并更新帖子字段。
    #[allow(clippy::too_many_arguments)]
    async fn apply_save(
        &self,
        post_id: i64,
        title: &str,
        body: &str,
        media_ids: &[i64],
        cover_media_id: Option<i64>,
        featured: bool,
        now: i64,
    ) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::apply_save");
        let ids = self.normalize_media_ids(media_ids).await?;
        let rows = self.collection_repo.list_media_by_ids(&ids).await?;
        let taken_from = rows.iter().map(|r| r.taken_at).min();
        let taken_to = rows.iter().map(|r| r.taken_at).max();
        let cover = match cover_media_id {
            Some(c) if !ids.contains(&c) => {
                return Err(AppError::BadRequest("封面必须是帖子里的媒体".to_string()));
            }
            Some(c) => Some(c),
            None => ids.first().copied(), // 没指定封面 → 用第一张
        };
        self.post_repo
            .save_with_media(
                post_id, title, body, featured, cover, taken_from, taken_to, &ids, now,
            )
            .await?;
        self.admin_get(post_id).await
    }

    /// 新建草稿帖（可以带一批已经圈好的媒体）。
    pub async fn admin_create(
        &self,
        req: CreatePostRequest,
        now: i64,
    ) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_create");
        let (title, body) = normalize_content(&req.title, &req.body)?;
        self.normalize_media_ids(&req.media_ids).await?; // 先校验，失败就不要留下空草稿
        let post_id = self.post_repo.insert_draft(now).await?;
        match self
            .apply_save(post_id, &title, &body, &req.media_ids, None, false, now)
            .await
        {
            Ok(detail) => Ok(detail),
            Err(err) => {
                let _ = self.post_repo.delete_post(post_id).await;
                Err(err)
            }
        }
    }

    /// 保存编辑：标题、正文、完整有序媒体列表、封面、精选。
    pub async fn admin_update(
        &self,
        id: i64,
        req: UpdatePostRequest,
        now: i64,
    ) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_update");
        self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        let (title, body) = normalize_content(&req.title, &req.body)?;
        self.apply_save(
            id,
            &title,
            &body,
            &req.media_ids,
            req.cover_media_id,
            req.featured,
            now,
        )
        .await
    }

    /// 往帖子末尾追加媒体（已在帖子里的自动跳过）。
    pub async fn admin_add_media(
        &self,
        id: i64,
        req: AddPostMediaRequest,
        now: i64,
    ) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_add_media");
        let row = self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        let mut combined = self.post_repo.media_ids_for_post(id).await?;
        combined.extend(req.media_ids);
        self.apply_save(
            id,
            &row.title,
            &row.body,
            &combined,
            row.cover_media_id,
            row.featured != 0,
            now,
        )
        .await
    }

    /// 发布：必须有标题、至少一张媒体；发布时间 = 传入的 now（测试可以传模拟时间）。
    pub async fn admin_publish(&self, id: i64, now: i64) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_publish");
        let row = self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        if row.title.trim().is_empty() {
            return Err(AppError::BadRequest("先写个标题再发布".to_string()));
        }
        if self.post_repo.media_ids_for_post(id).await?.is_empty() {
            return Err(AppError::BadRequest(
                "帖子至少要有一张照片或视频".to_string(),
            ));
        }
        let (md, year) = local_md_year(now);
        self.post_repo
            .set_published(id, now, &md, year, now)
            .await?;
        tracing::info!(post_id = id, featured = row.featured != 0, "帖子已发布");
        self.admin_get(id).await
    }

    /// 撤回草稿：从浏览者首页消失，回到后台草稿箱。
    pub async fn admin_unpublish(&self, id: i64, now: i64) -> Result<AdminPostDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_unpublish");
        let row = self.post_repo.get(id).await?.ok_or(AppError::NotFound)?;
        if row.status != "draft" {
            self.post_repo.set_draft(id, now).await?;
            tracing::info!(post_id = id, "帖子已撤回为草稿");
        }
        self.admin_get(id).await
    }

    pub async fn admin_delete(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::post::admin::admin_delete");
        if !self.post_repo.delete_post(id).await? {
            return Err(AppError::NotFound);
        }
        tracing::info!(post_id = id, "删除帖子");
        Ok(())
    }
}
