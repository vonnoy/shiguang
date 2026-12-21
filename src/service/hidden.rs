//! 设备维度隐藏：记录 (viewer_id, media_id)，按设备过滤媒体且不删原文件。

use std::collections::HashMap;

use crate::error::AppError;
use crate::models::{HiddenGroup, HiddenItem, HideRequest, MediaItem};
use crate::repository::collection::CollectionRepository;
use crate::repository::hidden::HiddenRepository;
use crate::repository::media::MediaRepository;

/// 允许的隐藏原因（和 migration 里的 CHECK 约束一致）
pub const REASONS: &[&str] = &["duplicate", "ugly", "private"];

/// viewer_id 只能是 1~64 位的字母/数字/`-`/`_`/`.`（前端生成的是 UUID）。
pub fn validate_viewer_id(raw: &str) -> Result<String, AppError> {
    let v = raw.trim();
    if v.is_empty() || v.len() > 64 {
        return Err(AppError::BadRequest("viewer id 不合法".to_string()));
    }
    if !v
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(AppError::BadRequest("viewer id 不合法".to_string()));
    }
    Ok(v.to_string())
}

/// 设备隐藏服务。
pub struct HiddenService {
    hidden_repo: HiddenRepository,
    media_repo: MediaRepository,
    collection_repo: CollectionRepository,
}

impl HiddenService {
    pub fn new(
        hidden_repo: HiddenRepository,
        media_repo: MediaRepository,
        collection_repo: CollectionRepository,
    ) -> Self {
        Self {
            hidden_repo,
            media_repo,
            collection_repo,
        }
    }

    /// 浏览者隐藏一张媒体（同一张再次隐藏会更新原因）。
    pub async fn hide(&self, viewer_raw: &str, req: HideRequest) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::hidden::hide");
        let viewer = validate_viewer_id(viewer_raw)?;
        if !REASONS.contains(&req.reason.as_str()) {
            return Err(AppError::BadRequest(format!(
                "隐藏原因只能是 {} 之一，收到 {}",
                REASONS.join(" / "),
                req.reason
            )));
        }
        if self.media_repo.get_by_id(req.media_id).await?.is_none() {
            return Err(AppError::NotFound);
        }
        self.hidden_repo
            .hide(
                &viewer,
                req.media_id,
                &req.reason,
                chrono::Utc::now().timestamp(),
            )
            .await?;
        tracing::info!(viewer = %viewer, media_id = req.media_id, reason = %req.reason, "浏览者隐藏了一张媒体");
        Ok(())
    }

    /// 后台：被隐藏列表，按原因分组（只返回有记录的原因组）。
    pub async fn admin_list(&self) -> Result<Vec<HiddenGroup>, AppError> {
        let _timing_step = crate::timing::Step::new("service::hidden::admin_list");
        let rows = self.hidden_repo.list_all().await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let mut media_ids: Vec<i64> = rows.iter().map(|r| r.media_id).collect();
        media_ids.sort_unstable();
        media_ids.dedup();
        let media_map: HashMap<i64, MediaItem> = self
            .collection_repo
            .list_media_by_ids(&media_ids)
            .await?
            .into_iter()
            .map(|r| {
                let item = MediaItem::from(r);
                (item.id, item)
            })
            .collect();

        let mut groups: Vec<HiddenGroup> = Vec::new();
        for reason in REASONS {
            let items: Vec<HiddenItem> = rows
                .iter()
                .filter(|r| r.reason == *reason)
                .filter_map(|r| {
                    media_map.get(&r.media_id).map(|m| HiddenItem {
                        viewer_id: r.viewer_id.clone(),
                        hidden_at: r.hidden_at,
                        media: m.clone(),
                    })
                })
                .collect();
            if !items.is_empty() {
                groups.push(HiddenGroup {
                    reason: reason.to_string(),
                    items,
                });
            }
        }
        Ok(groups)
    }

    /// 后台：恢复某台设备对某张媒体的隐藏（删掉那条隐藏记录）。
    pub async fn admin_restore(&self, viewer_id: &str, media_id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::hidden::admin_restore");
        if !self.hidden_repo.restore(viewer_id, media_id).await? {
            return Err(AppError::NotFound);
        }
        tracing::info!(viewer = viewer_id, media_id, "后台恢复被隐藏的媒体");
        Ok(())
    }
}

impl HiddenService {
    /// 撤销本设备对某张媒体的隐藏（幂等：本来就没隐藏也返回成功）。
    pub async fn unhide(&self, viewer_raw: &str, media_id: i64) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::hidden::unhide");
        let viewer = validate_viewer_id(viewer_raw)?;
        self.hidden_repo.restore(&viewer, media_id).await?;
        tracing::info!(viewer = %viewer, media_id, "浏览者撤销隐藏了一张媒体");
        Ok(())
    }
}
