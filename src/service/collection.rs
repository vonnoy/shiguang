//! 合集：标签聚合出的媒体集合 + collection_meta 的简介/置顶图。

use std::collections::{HashMap, HashSet};

use crate::error::AppError;
use crate::models::{
    AdminCollectionDetail, CollectionDetail, CollectionSummary, MediaItem, MediaRow,
};
use crate::repository::collection::CollectionRepository;
use crate::repository::tag::TagRepository;
use crate::service::media as media_service;

/// 标签维度白名单（和 migrations/0003_phase3.sql 的 CHECK 约束一致）
pub const DIMENSIONS: &[&str] = &["location", "subject", "person", "event"];
/// 一句简介最多多少字
pub const MAX_DESCRIPTION_CHARS: usize = 200;
/// 最多置顶几张
pub const MAX_PINNED: usize = 3;
/// 标签名最多多少字
pub const MAX_TAG_VALUE_CHARS: usize = 40;

pub fn validate_dimension(dimension: &str) -> Result<(), AppError> {
    if DIMENSIONS.contains(&dimension) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "dimension 只能是 {} 之一，收到 {dimension}",
            DIMENSIONS.join(" / ")
        )))
    }
}

/// 规整标签名：去掉首尾空白，不允许空、不允许控制字符、最多 40 字。
pub fn normalize_tag_value(value: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("标签名不能为空".to_string()));
    }
    if trimmed.chars().count() > MAX_TAG_VALUE_CHARS {
        return Err(AppError::BadRequest(format!(
            "标签名最多 {MAX_TAG_VALUE_CHARS} 个字"
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest("标签名不能包含控制字符".to_string()));
    }
    Ok(trimmed.to_string())
}

/// 解析 collection_meta 里的置顶 id 列表；坏数据当空列表处理，去重并保持顺序。
fn parse_pinned_ids(json: &str) -> Vec<i64> {
    let ids: Vec<i64> = serde_json::from_str(json).unwrap_or_default();
    let mut seen = HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// 合集服务：标签聚合出的合集列表、详情、时间轴分页与后台简介/置顶编辑。
pub struct CollectionService {
    collection_repo: CollectionRepository,
    tag_repo: TagRepository,
}

impl CollectionService {
    pub fn new(collection_repo: CollectionRepository, tag_repo: TagRepository) -> Self {
        Self {
            collection_repo,
            tag_repo,
        }
    }

    /// 把置顶 id 解析成媒体行：过滤掉已不存在 / 已不属于这个合集的，保持置顶顺序。
    async fn resolve_pinned(
        &self,
        tag_id: i64,
        pinned_ids: &[i64],
        viewer: Option<&str>,
    ) -> Result<Vec<MediaRow>, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::resolve_pinned");
        if pinned_ids.is_empty() {
            return Ok(Vec::new());
        }
        // viewer：这台设备隐藏的置顶图也跳过（整理者后台传 None，看到完整的置顶）
        let valid: HashSet<i64> = self
            .collection_repo
            .filter_ids_in_tag(tag_id, pinned_ids, viewer)
            .await?
            .into_iter()
            .collect();
        let ordered: Vec<i64> = pinned_ids
            .iter()
            .copied()
            .filter(|id| valid.contains(id))
            .collect();
        let rows = self.collection_repo.list_media_by_ids(&ordered).await?;
        let mut by_id: HashMap<i64, MediaRow> = rows.into_iter().map(|r| (r.id, r)).collect();
        Ok(ordered
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect())
    }

    /// 首页合集入口列表：每个有媒体的标签是一条，按最近有内容排序（数量/封面按该设备未隐藏的算）。
    pub async fn list_summaries(
        &self,
        viewer: Option<&str>,
    ) -> Result<Vec<CollectionSummary>, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::list_summaries");
        let aggs = self.collection_repo.list_aggregates(viewer).await?;
        self.build_summaries(aggs, viewer).await
    }

    /// 把聚合结果批量组装成合集摘要：meta、置顶校验、兜底封面都批量查，避免每合集 N+1。
    async fn build_summaries(
        &self,
        aggs: Vec<crate::repository::collection::CollectionAgg>,
        viewer: Option<&str>,
    ) -> Result<Vec<CollectionSummary>, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::build_summaries");
        if aggs.is_empty() {
            return Ok(Vec::new());
        }
        let meta_map: HashMap<(String, String), crate::repository::collection::CollectionMetaRow> =
            self.collection_repo
                .list_all_meta()
                .await?
                .into_iter()
                .map(|m| ((m.dimension.clone(), m.value.clone()), m))
                .collect();
        let mut pinned_by_tag: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut all_pinned: Vec<i64> = Vec::new();
        let mut tag_ids: Vec<i64> = Vec::with_capacity(aggs.len());
        for agg in &aggs {
            tag_ids.push(agg.tag_id);
            if let Some(meta) = meta_map.get(&(agg.dimension.clone(), agg.value.clone())) {
                let ids = parse_pinned_ids(&meta.pinned_media_ids_json);
                if !ids.is_empty() {
                    all_pinned.extend(ids.iter().copied());
                    pinned_by_tag.insert(agg.tag_id, ids);
                }
            }
        }
        all_pinned.sort_unstable();
        all_pinned.dedup();
        let valid_pairs: HashSet<(i64, i64)> = self
            .collection_repo
            .valid_tag_media_pairs(&tag_ids, &all_pinned, viewer)
            .await?
            .into_iter()
            .collect();
        // 每个合集按置顶顺序取第一张仍有效的置顶图
        let mut first_pinned: HashMap<i64, i64> = HashMap::new();
        for (tag_id, ids) in &pinned_by_tag {
            if let Some(id) = ids
                .iter()
                .copied()
                .find(|id| valid_pairs.contains(&(*tag_id, *id)))
            {
                first_pinned.insert(*tag_id, id);
            }
        }
        let mut pinned_ids: Vec<i64> = first_pinned.values().copied().collect();
        pinned_ids.sort_unstable();
        pinned_ids.dedup();
        let pinned_rows: HashMap<i64, MediaRow> = self
            .collection_repo
            .list_media_by_ids(&pinned_ids)
            .await?
            .into_iter()
            .map(|r| (r.id, r))
            .collect();
        let need_newest: Vec<i64> = aggs
            .iter()
            .filter(|a| {
                !first_pinned
                    .get(&a.tag_id)
                    .is_some_and(|id| pinned_rows.contains_key(id))
            })
            .map(|a| a.tag_id)
            .collect();
        let newest: HashMap<i64, MediaRow> = self
            .collection_repo
            .newest_media_for_tags(&need_newest, viewer)
            .await?
            .into_iter()
            .map(|r| (r.tag_id, r.media))
            .collect();
        let mut out = Vec::with_capacity(aggs.len());
        for agg in aggs {
            let description = meta_map
                .get(&(agg.dimension.clone(), agg.value.clone()))
                .map(|m| m.description.clone())
                .unwrap_or_default();
            let cover = first_pinned
                .get(&agg.tag_id)
                .and_then(|id| pinned_rows.get(id))
                .or_else(|| newest.get(&agg.tag_id))
                .cloned();
            out.push(CollectionSummary {
                dimension: agg.dimension,
                value: agg.value,
                description,
                count: agg.count,
                cover: cover.map(MediaItem::from),
            });
        }
        Ok(out)
    }

    /// 浏览者搜索——合集名或简介包含关键词（不区分大小写，按最近有内容排序取前 limit 个）。
    pub async fn search_summaries(
        &self,
        query_lower: &str,
        viewer: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CollectionSummary>, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::search_summaries");
        // 3 个字及以上走 trigram FTS5；更短的查询回退到子串匹配
        let fts = if query_lower.chars().count() >= 3 {
            let match_query = fts_phrase(query_lower);
            let tag_ids: std::collections::HashSet<i64> = self
                .collection_repo
                .fts_tag_ids(&match_query)
                .await
                .unwrap_or_default()
                .into_iter()
                .collect();
            let meta_keys: std::collections::HashSet<(String, String)> = self
                .collection_repo
                .fts_collection_meta_keys(&match_query)
                .await
                .unwrap_or_default()
                .into_iter()
                .collect();
            Some((tag_ids, meta_keys))
        } else {
            None
        };
        let meta_map: HashMap<(String, String), crate::repository::collection::CollectionMetaRow> =
            self.collection_repo
                .list_all_meta()
                .await?
                .into_iter()
                .map(|m| ((m.dimension.clone(), m.value.clone()), m))
                .collect();
        let aggs = self.collection_repo.list_aggregates(viewer).await?;
        let mut matched_aggs = Vec::new();
        for agg in aggs {
            if matched_aggs.len() >= limit {
                break;
            }
            let description = meta_map
                .get(&(agg.dimension.clone(), agg.value.clone()))
                .map(|m| m.description.as_str())
                .unwrap_or("");
            let matched = match &fts {
                Some((tag_ids, meta_keys)) => {
                    tag_ids.contains(&agg.tag_id)
                        || meta_keys.contains(&(agg.dimension.clone(), agg.value.clone()))
                }
                None => {
                    agg.value.to_lowercase().contains(query_lower)
                        || description.to_lowercase().contains(query_lower)
                }
            };
            if matched {
                matched_aggs.push(agg);
            }
        }
        self.build_summaries(matched_aggs, viewer).await
    }

    /// 浏览者合集页：简介 + 封面 + 置顶 + 总数（时间轴走 list_media 分页接口）。
    pub async fn detail(
        &self,
        dimension: &str,
        value: &str,
        viewer: Option<&str>,
    ) -> Result<CollectionDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::detail");
        validate_dimension(dimension)?;
        let tag = self
            .tag_repo
            .find_tag(dimension, value)
            .await?
            .ok_or(AppError::NotFound)?;
        let total = self.collection_repo.count_tag_media(tag.id, viewer).await?;
        if total == 0 {
            return Err(AppError::NotFound); // 没有媒体的标签不成为合集
        }
        let meta = self.collection_repo.get_meta(dimension, value).await?;
        let description = meta
            .as_ref()
            .map(|m| m.description.clone())
            .unwrap_or_default();
        let pinned_ids = meta
            .as_ref()
            .map(|m| parse_pinned_ids(&m.pinned_media_ids_json))
            .unwrap_or_default();
        let pinned_rows = self.resolve_pinned(tag.id, &pinned_ids, viewer).await?;
        let cover_row = match pinned_rows.first() {
            Some(row) => Some(row.clone()),
            None => {
                self.collection_repo
                    .newest_media_for_tag(tag.id, viewer)
                    .await?
            }
        };
        Ok(CollectionDetail {
            dimension: dimension.to_string(),
            value: value.to_string(),
            description,
            total,
            cover: cover_row.map(MediaItem::from),
            // 置顶图在顶部单独展示；下面的时间轴仍然包含合集里的全部媒体
            pinned: pinned_rows.into_iter().map(MediaItem::from).collect(),
        })
    }

    /// 合集页时间轴分页（游标规则与时间轴一致，见 service::media）。
    pub async fn list_media(
        &self,
        dimension: &str,
        value: &str,
        cursor: Option<&str>,
        limit: i64,
        desc: bool,
        viewer: Option<&str>,
    ) -> Result<(Vec<MediaRow>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::list_media");
        validate_dimension(dimension)?;
        if limit <= 0 {
            return Err(AppError::BadRequest("limit 必须大于 0".to_string()));
        }
        let limit = limit.min(media_service::MAX_LIMIT);
        let tag = self
            .tag_repo
            .find_tag(dimension, value)
            .await?
            .ok_or(AppError::NotFound)?;
        if self.collection_repo.count_tag_media(tag.id, viewer).await? == 0 {
            return Err(AppError::NotFound);
        }
        let cursor = match cursor {
            Some(c) if !c.is_empty() => Some(media_service::decode_cursor(c)?),
            _ => None,
        };

        let mut rows = self
            .collection_repo
            .list_media_page_for_tag(tag.id, cursor, limit + 1, desc, viewer)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.truncate(limit as usize);
        }
        let next_cursor = if has_more {
            rows.last()
                .map(|r| media_service::encode_cursor(r.taken_at, r.id))
        } else {
            None
        };
        Ok((rows, next_cursor))
    }

    /// 后台合集编辑视图：简介 + 置顶 id + 总数（失效的置顶会被自动清理掉）。
    pub async fn admin_detail(
        &self,
        dimension: &str,
        value: &str,
    ) -> Result<AdminCollectionDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::admin_detail");
        validate_dimension(dimension)?;
        let tag = self
            .tag_repo
            .find_tag(dimension, value)
            .await?
            .ok_or(AppError::NotFound)?;
        let total = self.collection_repo.count_tag_media(tag.id, None).await?;
        let meta = self.collection_repo.get_meta(dimension, value).await?;
        let description = meta
            .as_ref()
            .map(|m| m.description.clone())
            .unwrap_or_default();
        let pinned_ids = meta
            .as_ref()
            .map(|m| parse_pinned_ids(&m.pinned_media_ids_json))
            .unwrap_or_default();
        let pinned_rows = self.resolve_pinned(tag.id, &pinned_ids, None).await?;
        let valid_ids: Vec<i64> = pinned_rows.iter().map(|r| r.id).collect();
        Ok(AdminCollectionDetail {
            dimension: dimension.to_string(),
            value: value.to_string(),
            description,
            total,
            pinned_ids: valid_ids,
            pinned: pinned_rows.into_iter().map(MediaItem::from).collect(),
        })
    }

    /// 保存合集简介 + 置顶图。
    /// 校验：简介 ≤ 200 字；置顶 ≤ 3 张；每张置顶必须属于该合集；重复 id 自动去重。
    pub async fn update_meta(
        &self,
        dimension: &str,
        value: &str,
        description: &str,
        pinned_media_ids: &[i64],
    ) -> Result<AdminCollectionDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::collection::update_meta");
        validate_dimension(dimension)?;
        let tag = self
            .tag_repo
            .find_tag(dimension, value)
            .await?
            .ok_or(AppError::NotFound)?;

        let description = description.trim();
        if description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(AppError::BadRequest(format!(
                "简介最多 {MAX_DESCRIPTION_CHARS} 字"
            )));
        }

        let mut seen = HashSet::new();
        let mut clean_ids = Vec::new();
        for id in pinned_media_ids {
            if !seen.insert(*id) {
                continue; // 重复的忽略
            }
            if !self.collection_repo.tag_contains_media(tag.id, *id).await? {
                return Err(AppError::BadRequest(format!(
                    "媒体 {id} 不在这个合集里，不能置顶"
                )));
            }
            clean_ids.push(*id);
        }
        if clean_ids.len() > MAX_PINNED {
            return Err(AppError::BadRequest(format!("最多置顶 {MAX_PINNED} 张")));
        }

        let json = serde_json::to_string(&clean_ids)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("序列化置顶 id 失败：{e}")))?;
        self.collection_repo
            .upsert_meta(dimension, value, description, &json)
            .await?;
        tracing::info!(
            dimension,
            value,
            pinned = clean_ids.len(),
            "保存合集简介与置顶"
        );
        self.admin_detail(dimension, value).await
    }
}

/// 把用户输入包成 FTS5 短语查询（转义双引号）。
pub fn fts_phrase(raw: &str) -> String {
    format!("\"{}\"", raw.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_ids_parse_dedups_and_tolerates_garbage() {
        assert_eq!(parse_pinned_ids("[3,1,3,2]"), vec![3, 1, 2]);
        assert_eq!(parse_pinned_ids("not json"), Vec::<i64>::new());
        assert_eq!(parse_pinned_ids(""), Vec::<i64>::new());
    }

    #[test]
    fn tag_value_normalization() {
        assert_eq!(normalize_tag_value("  客厅 ").unwrap(), "客厅");
        assert!(normalize_tag_value("   ").is_err());
        assert!(normalize_tag_value(&"猫".repeat(41)).is_err());
        assert!(normalize_tag_value("a\nb").is_err());
        assert!(validate_dimension("location").is_ok());
        assert!(validate_dimension("color").is_err());
    }
}
