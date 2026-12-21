//! 标签服务：标签管理、批量打标、标签合并与待整理队列。

use crate::error::AppError;
use crate::models::{
    AdminQueueItem, BatchTagRequest, BatchTagResponse, MediaItem, MergeTagsRequest,
    MergeTagsResponse, QueueDay, TagBrief, TagWithCount,
};
use crate::repository::collection::CollectionRepository;
use std::sync::Arc;

use crate::repository::tag::{TagRepository, group_tags_by_media};
use crate::service::auto_collection::AutoCollectionService;
use crate::service::collection::{normalize_tag_value, validate_dimension};

/// 待整理队列：每天最多返回多少张
const QUEUE_ITEMS_PER_DAY: i64 = 60;
const QUEUE_MAX_DAYS: i64 = 30;

/// 标签服务：标签管理、批量打标、标签合并、待整理队列。
pub struct TagService {
    tag_repo: TagRepository,
    collection_repo: CollectionRepository,
    auto_collection_service: Arc<AutoCollectionService>,
}

impl TagService {
    pub fn new(
        tag_repo: TagRepository,
        collection_repo: CollectionRepository,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            tag_repo,
            collection_repo,
            auto_collection_service,
        }
    }

    pub async fn list_tags(&self) -> Result<Vec<TagWithCount>, AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::list_tags");
        Ok(self.tag_repo.list_tags().await?)
    }

    /// 新建标签（已存在则返回已有的）。返回 (标签, 是否新建)。
    pub async fn create_tag(
        &self,
        dimension: &str,
        value: &str,
    ) -> Result<(TagBrief, bool), AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::create_tag");
        validate_dimension(dimension)?;
        let value = normalize_tag_value(value)?;
        let (row, created) = self.tag_repo.upsert_tag(dimension, &value).await?;
        Ok((
            TagBrief {
                id: row.id,
                dimension: row.dimension,
                value: row.value,
            },
            created,
        ))
    }

    /// 删除标签：关联的 media_tag 由外键级联删除，合集的 collection_meta 也一起清掉。
    pub async fn delete_tag(&self, id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::delete_tag");
        let tag = self.tag_repo.get_tag(id).await?.ok_or(AppError::NotFound)?;
        self.collection_repo
            .delete_meta(&tag.dimension, &tag.value)
            .await?;
        self.tag_repo.delete_tag(id).await?;
        self.auto_collection_service.mark_dirty();
        tracing::info!(tag_id = id, dimension = %tag.dimension, value = %tag.value, "删除标签");
        Ok(())
    }

    /// 批量打标：
    /// - add 里不存在的标签自动创建（打标"客厅"即可，不用先建标签）
    /// - remove 里不存在的标签直接忽略
    /// - mark_reviewed 省略时：有 add 就默认标为已整理（从待整理队列里消失），只删标签则不动
    pub async fn batch_tag(&self, req: BatchTagRequest) -> Result<BatchTagResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::batch_tag");
        let mut media_ids = req.media_ids;
        media_ids.sort_unstable();
        media_ids.dedup();
        if media_ids.is_empty() {
            return Err(AppError::BadRequest("media_ids 不能为空".to_string()));
        }
        if req.add.is_empty() && req.remove.is_empty() && req.mark_reviewed.is_none() {
            return Err(AppError::BadRequest("没有要做的操作".to_string()));
        }

        // 媒体 id 必须都存在，避免静默给不存在的 id 打标
        let existing = self.tag_repo.existing_media_count(&media_ids).await? as usize;
        if existing != media_ids.len() {
            return Err(AppError::BadRequest(format!(
                "有媒体不存在（提交 {} 个，实际存在 {existing} 个）",
                media_ids.len()
            )));
        }

        // add：校验 + 自动建标签
        let mut add_tag_ids = Vec::new();
        let mut tags_out = Vec::new();
        for tag in &req.add {
            let (brief, _created) = self.create_tag(&tag.dimension, &tag.value).await?;
            if !add_tag_ids.contains(&brief.id) {
                add_tag_ids.push(brief.id);
                tags_out.push(brief);
            }
        }

        // remove：不存在的标签没有关联可删，忽略
        let mut remove_tag_ids = Vec::new();
        for tag in &req.remove {
            validate_dimension(&tag.dimension)?;
            let value = normalize_tag_value(&tag.value)?;
            if let Some(row) = self.tag_repo.find_tag(&tag.dimension, &value).await? {
                remove_tag_ids.push(row.id);
            }
        }

        let mark_reviewed = req.mark_reviewed.or({
            if !add_tag_ids.is_empty() {
                Some(true)
            } else {
                None
            }
        });

        let (added, removed) = self
            .tag_repo
            .apply_media_tags(&media_ids, &add_tag_ids, &remove_tag_ids, mark_reviewed)
            .await?;
        if !add_tag_ids.is_empty() || !remove_tag_ids.is_empty() {
            self.auto_collection_service.mark_dirty();
        }

        Ok(BatchTagResponse {
            media_count: media_ids.len(),
            added,
            removed,
            tags: tags_out,
        })
    }

    /// 合并标签：把近义标签 from 迁入主标签 into。
    /// - 只能合并同一维度的标签；不能合并到自己
    /// - 媒体关联迁过去，冲突去重（保留已有的；手动来源优先于自动来源）
    /// - collection_meta（简介 / 置顶）一并迁移或合并，from 标签删除
    pub async fn merge_tags(&self, req: MergeTagsRequest) -> Result<MergeTagsResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::merge_tags");
        if req.from_id == req.into_id {
            return Err(AppError::BadRequest("不能把标签合并到它自己".to_string()));
        }
        let from = self
            .tag_repo
            .get_tag(req.from_id)
            .await?
            .ok_or(AppError::NotFound)?;
        let into = self
            .tag_repo
            .get_tag(req.into_id)
            .await?
            .ok_or(AppError::NotFound)?;
        if from.dimension != into.dimension {
            return Err(AppError::BadRequest(
                "只能合并同一维度的标签（地点并入地点、主题并入主题…）".to_string(),
            ));
        }
        let (moved, deduped) = self.tag_repo.merge_tags(&from, &into).await?;
        self.auto_collection_service.mark_dirty();
        tracing::info!(
            from_id = from.id,
            into_id = into.id,
            moved,
            deduped,
            "合并标签"
        );
        Ok(MergeTagsResponse {
            moved,
            deduped,
            into: TagBrief {
                id: into.id,
                dimension: into.dimension,
                value: into.value,
            },
        })
    }

    /// 待整理队列：还没整理（reviewed = 0）的媒体，按拍摄日期（本地）分组，新的日期在前。
    pub async fn queue(&self, days: i64) -> Result<Vec<QueueDay>, AppError> {
        let _timing_step = crate::timing::Step::new("service::tag::queue");
        let days = days.clamp(1, QUEUE_MAX_DAYS);
        let day_keys = self.tag_repo.list_unreviewed_days(days).await?;
        let mut out = Vec::with_capacity(day_keys.len());
        for (md, year) in day_keys {
            let rows = self
                .tag_repo
                .list_unreviewed_by_day(&md, year, QUEUE_ITEMS_PER_DAY)
                .await?;
            let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
            let mut tag_map = group_tags_by_media(self.tag_repo.tags_for_media(&ids).await?);
            let items = rows
                .into_iter()
                .map(|row| {
                    let reviewed = row.reviewed != 0;
                    let tags = tag_map.remove(&row.id).unwrap_or_default();
                    AdminQueueItem {
                        item: MediaItem::from(row),
                        reviewed,
                        tags,
                    }
                })
                .collect();
            out.push(QueueDay {
                date: format!("{year:04}-{md}"),
                year,
                md,
                items,
            });
        }
        Ok(out)
    }
}
