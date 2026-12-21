//! 自动合集：按「同月同地点」与「事件簇」聚类标签并落库；数据变化时按需重算。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::AppError;
use crate::models::{AdminAutoCollection, AutoCollectionDetail, AutoCollectionSummary, MediaItem};
use crate::repository::auto_collection::AutoCollectionRepository;
use crate::repository::auto_collection::AutoCollectionRow;

/// 形成一个自动合集最少需要几张媒体
pub const MIN_CLUSTER: i64 = 3;

struct Candidate {
    kind: &'static str,
    label: String,
    description: String,
    media_ids: Vec<i64>,
}

fn decode_ids(json: &str) -> Vec<i64> {
    serde_json::from_str(json).unwrap_or_default()
}

/// 自动合集服务：同月同地点 / 事件簇的聚类、落库与查询。
pub struct AutoCollectionService {
    repo: AutoCollectionRepository,
    /// 媒体/标签变化后置位，读取时再重算，避免每次轮询都全量聚类
    dirty: AtomicBool,
}

impl AutoCollectionService {
    pub fn new(repo: AutoCollectionRepository) -> Self {
        Self {
            repo,
            dirty: AtomicBool::new(true),
        }
    }

    /// 标记自动合集结果已过期（媒体或标签发生变化后调用）。
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Release);
    }

    async fn rows_if_dirty(&self, now: i64) -> Result<Vec<AutoCollectionRow>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::rows_if_dirty");
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return Ok(self.repo.list_all().await?);
        }
        match self.regenerate(now).await {
            Ok(rows) => Ok(rows),
            Err(e) => {
                self.dirty.store(true, Ordering::Release);
                Err(e)
            }
        }
    }

    /// 按规则扫描当前标签数据，算出所有候选自动合集（不写库）。
    async fn compute_candidates(&self) -> Result<Vec<Candidate>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::compute_candidates");
        let mut out = Vec::new();

        for c in self.repo.location_month_clusters(MIN_CLUSTER).await? {
            let ids = self
                .repo
                .media_ids_for_location_month(c.tag_id, c.year, &c.month)
                .await?;
            if ids.len() < MIN_CLUSTER as usize {
                continue;
            }
            let month_num: u32 = c.month.parse().unwrap_or(0);
            out.push(Candidate {
                kind: "location_month",
                label: format!("{} · {}年{}月", c.location, c.year, month_num),
                description: format!(
                    "{} 年 {} 月，在{}拍下的照片，由系统自动整理。",
                    c.year, month_num, c.location
                ),
                media_ids: ids,
            });
        }

        for c in self.repo.event_clusters(MIN_CLUSTER).await? {
            let ids = self.repo.media_ids_for_tag(c.tag_id).await?;
            if ids.len() < MIN_CLUSTER as usize {
                continue;
            }
            out.push(Candidate {
                kind: "event",
                label: c.event.clone(),
                description: format!(
                    "和「{}」有关的 {} 张照片，由系统自动整理。",
                    c.event,
                    ids.len()
                ),
                media_ids: ids,
            });
        }

        Ok(out)
    }

    /// 重算并落库（内容没变不写），清理不再生成且未固定的旧记录，返回全部记录。
    pub async fn regenerate(&self, now: i64) -> Result<Vec<AutoCollectionRow>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::regenerate");
        let candidates = self.compute_candidates().await?;
        let existing = self.repo.list_all().await?;

        for c in &candidates {
            let json = serde_json::to_string(&c.media_ids).map_err(|e| {
                AppError::Internal(anyhow::anyhow!("序列化自动合集媒体 id 失败：{e}"))
            })?;
            self.repo
                .upsert(c.kind, &c.label, &c.description, &json, now)
                .await?;
        }

        let cand_keys: HashSet<(&str, &str)> = candidates
            .iter()
            .map(|c| (c.kind, c.label.as_str()))
            .collect();
        for row in &existing {
            let keep =
                row.pinned != 0 || cand_keys.contains(&(row.kind.as_str(), row.label.as_str()));
            if !keep {
                self.repo.delete_by_id(row.id).await?;
            }
        }

        Ok(self.repo.list_all().await?)
    }

    /// 按存储的 id 顺序取媒体（过滤掉已不存在/被这台设备隐藏的），保持顺序。
    async fn ordered_media(
        &self,
        ids: &[i64],
        viewer: Option<&str>,
    ) -> Result<Vec<MediaItem>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::ordered_media");
        let rows = self.repo.media_rows_by_ids(ids, viewer).await?;
        let mut by_id: HashMap<i64, crate::models::MediaRow> =
            rows.into_iter().map(|r| (r.id, r)).collect();
        Ok(ids
            .iter()
            .filter_map(|id| by_id.remove(id))
            .map(MediaItem::from)
            .collect())
    }

    /// 浏览者侧：重算 → 去掉被忽略的 → 按设备隐藏过滤（过滤后空了的不出现）。
    /// 列表只需要数量和封面：只查可见 id 集合 + 单张封面，不再把每个合集所有媒体行都加载出来。
    pub async fn list_for_viewer(
        &self,
        viewer: Option<&str>,
        now: i64,
    ) -> Result<Vec<AutoCollectionSummary>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::list_for_viewer");
        let rows = self.rows_if_dirty(now).await?;
        let mut out = Vec::new();
        for row in rows.iter().filter(|r| r.ignored == 0) {
            let ids = decode_ids(&row.media_ids_json);
            if ids.is_empty() {
                continue;
            }
            let visible = self.repo.visible_ids_by_ids(&ids, viewer).await?;
            if visible.is_empty() {
                continue;
            }
            let cover = match ids.iter().copied().find(|id| visible.contains(id)) {
                Some(cover_id) => self
                    .repo
                    .media_rows_by_ids(&[cover_id], viewer)
                    .await?
                    .into_iter()
                    .next(),
                None => None,
            };
            out.push(AutoCollectionSummary {
                id: row.id,
                kind: row.kind.clone(),
                label: row.label.clone(),
                description: row.description.clone(),
                count: visible.len() as i64,
                cover: cover.map(MediaItem::from),
                pinned: row.pinned != 0,
            });
        }
        Ok(out)
    }

    /// 浏览者侧：自动合集详情（全部媒体，新的在前）。
    pub async fn detail(
        &self,
        id: i64,
        viewer: Option<&str>,
        now: i64,
    ) -> Result<AutoCollectionDetail, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::detail");
        let _ = self.rows_if_dirty(now).await?;
        let row = self.repo.get(id).await?.ok_or(AppError::NotFound)?;
        if row.ignored != 0 {
            return Err(AppError::NotFound);
        }
        let ids = decode_ids(&row.media_ids_json);
        let items = self.ordered_media(&ids, viewer).await?;
        if items.is_empty() {
            return Err(AppError::NotFound);
        }
        Ok(AutoCollectionDetail {
            id: row.id,
            kind: row.kind.clone(),
            label: row.label.clone(),
            description: row.description.clone(),
            count: items.len() as i64,
            cover: items.first().cloned(),
            pinned: row.pinned != 0,
            items,
        })
    }

    /// 后台：全部自动合集（含被忽略的；数量不排除任何设备的隐藏）。
    pub async fn admin_list(&self, now: i64) -> Result<Vec<AdminAutoCollection>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::admin_list");
        let rows = self.rows_if_dirty(now).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let ids = decode_ids(&row.media_ids_json);
            let items = self.ordered_media(&ids, None).await?;
            out.push(AdminAutoCollection {
                id: row.id,
                kind: row.kind,
                label: row.label,
                description: row.description,
                count: items.len() as i64,
                pinned: row.pinned != 0,
                ignored: row.ignored != 0,
                cover: items.first().cloned(),
            });
        }
        Ok(out)
    }

    pub async fn set_pinned(&self, id: i64, value: bool) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::set_pinned");
        if !self.repo.set_pinned(id, value).await? {
            return Err(AppError::NotFound);
        }
        self.mark_dirty();
        Ok(())
    }

    pub async fn set_ignored(&self, id: i64, value: bool) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_collection::set_ignored");
        if !self.repo.set_ignored(id, value).await? {
            return Err(AppError::NotFound);
        }
        self.mark_dirty();
        Ok(())
    }
}
