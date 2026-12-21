//! 媒体浏览服务：时间轴游标分页、详情、相邻切换、归档索引与 Live Photo 伴生查询。

use std::sync::Arc;

use crate::config::Config;
use crate::error::AppError;
use crate::models::MediaRow;
use crate::repository::hidden::HiddenRepository;
use crate::repository::media::MediaRepository;

pub const DEFAULT_LIMIT: i64 = 60;
pub const MAX_LIMIT: i64 = 200;

/// 游标编码成 "taken_at_id"，对前端不透明，原样带回即可。
pub fn encode_cursor(taken_at: i64, id: i64) -> String {
    format!("{taken_at}_{id}")
}

pub fn decode_cursor(raw: &str) -> Result<(i64, i64), AppError> {
    let bad = || AppError::BadRequest("cursor 格式不对".to_string());
    let (a, b) = raw.split_once('_').ok_or_else(bad)?;
    let taken_at = a.parse::<i64>().map_err(|_| bad())?;
    let id = b.parse::<i64>().map_err(|_| bad())?;
    Ok((taken_at, id))
}

/// 媒体浏览服务：时间轴分页、详情、相邻切换、归档索引。
pub struct MediaService {
    config: Arc<Config>,
    media_repo: MediaRepository,
    hidden_repo: HiddenRepository,
}

impl MediaService {
    pub fn new(
        config: Arc<Config>,
        media_repo: MediaRepository,
        hidden_repo: HiddenRepository,
    ) -> Self {
        Self {
            config,
            media_repo,
            hidden_repo,
        }
    }

    /// 该媒体是否对某台设备隐藏（含 Live Photo 伴生视频跟随主照片）。
    async fn hidden_for(&self, row: &MediaRow, viewer: Option<&str>) -> Result<bool, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::hidden_for");
        let Some(viewer) = viewer else {
            return Ok(false);
        };
        if self.hidden_repo.is_hidden(viewer, row.id).await? {
            return Ok(true);
        }
        if let Some(parent) = row.live_companion_of
            && self.hidden_repo.is_hidden(viewer, parent).await?
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// 取正常可见媒体（详情/相邻切换用）；对被隐藏设备返回 404，admin 绕过。
    pub async fn get_for_viewer(
        &self,
        id: i64,
        viewer: Option<&str>,
        is_admin: bool,
    ) -> Result<MediaRow, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::get_for_viewer");
        let row = self.get(id).await?;
        if !is_admin && self.hidden_for(&row, viewer).await? {
            return Err(AppError::NotFound);
        }
        Ok(row)
    }

    /// 取任意未删除媒体（/view /prepare /thumb /file 用）；隐藏媒体对普通请求返回 404。
    pub async fn get_any_for_viewer(
        &self,
        id: i64,
        viewer: Option<&str>,
        is_admin: bool,
    ) -> Result<MediaRow, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::get_any_for_viewer");
        let row = self.get_any_visible(id).await?;
        if !is_admin && self.hidden_for(&row, viewer).await? {
            return Err(AppError::NotFound);
        }
        Ok(row)
    }

    /// 时间轴游标分页：多取一条判断还有没有下一页，有才返回 next_cursor。
    /// 返回 (本页行, 下一页游标)。
    pub async fn list(
        &self,
        cursor: Option<&str>,
        limit: i64,
        desc: bool,
        exclude_viewer: Option<&str>,
    ) -> Result<(Vec<MediaRow>, Option<String>), AppError> {
        let _timing_step = crate::timing::Step::new("service::media::list");
        if limit <= 0 {
            return Err(AppError::BadRequest("limit 必须大于 0".to_string()));
        }
        let limit = limit.min(MAX_LIMIT);
        let cursor = match cursor {
            Some(c) if !c.is_empty() => Some(decode_cursor(c)?),
            _ => None,
        };

        let mut rows = self
            .media_repo
            .list_page(cursor, limit + 1, desc, exclude_viewer)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.truncate(limit as usize);
        }
        let next_cursor = if has_more {
            rows.last().map(|r| encode_cursor(r.taken_at, r.id))
        } else {
            None
        };
        Ok((rows, next_cursor))
    }

    pub async fn get(&self, id: i64) -> Result<MediaRow, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::get");
        self.media_repo
            .get_by_id(id)
            .await?
            .ok_or(AppError::NotFound)
    }

    /// 详情页左右切换的相邻媒体（prev = 更新的一张，next = 更旧的一张）。
    pub async fn neighbors(
        &self,
        id: i64,
        exclude_viewer: Option<&str>,
    ) -> Result<crate::models::MediaNeighbors, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::neighbors");
        let row = self.get(id).await?;
        let (prev, next) = self.media_repo.neighbors(&row, exclude_viewer).await?;
        Ok(crate::models::MediaNeighbors {
            prev: prev.map(crate::models::MediaItem::from),
            next: next.map(crate::models::MediaItem::from),
        })
    }

    /// 时间轴归档索引（本地年 → 月 → 数量），排除该设备隐藏 / 回收站 / Live 伴生视频。
    pub async fn archive(
        &self,
        exclude_viewer: Option<&str>,
    ) -> Result<Vec<crate::models::ArchiveYear>, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::archive");
        use crate::models::{ArchiveMonth, ArchiveYear};
        let rows = self.media_repo.archive_counts(exclude_viewer).await?;
        let mut out: Vec<ArchiveYear> = Vec::new();
        for row in rows {
            let month = format!("{:0>2}", row.month);
            if let Some(last) = out.last_mut()
                && last.year == row.year
            {
                last.count += row.count;
                last.months.push(ArchiveMonth {
                    month,
                    count: row.count,
                });
                continue;
            }
            out.push(ArchiveYear {
                year: row.year,
                count: row.count,
                months: vec![ArchiveMonth {
                    month,
                    count: row.count,
                }],
            });
        }
        Ok(out)
    }

    /// 取未删除的媒体（允许是 Live Photo 伴生视频；/view、/prepare、/thumb、/file 用）。
    pub async fn get_any_visible(&self, id: i64) -> Result<MediaRow, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::get_any_visible");
        self.media_repo
            .get_by_id_visible(id)
            .await?
            .ok_or(AppError::NotFound)
    }

    /// 按内容哈希聚合的重复媒体分组（后台展示用）。
    pub async fn duplicate_groups(&self) -> Result<Vec<crate::models::DuplicateGroup>, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::duplicate_groups");
        let groups = self.media_repo.duplicate_groups().await?;
        Ok(groups
            .into_iter()
            .map(|(hash, rows)| {
                let count = rows.len();
                let size = rows.first().map(|r| r.file_size).unwrap_or(0);
                crate::models::DuplicateGroup {
                    hash,
                    count,
                    size,
                    items: rows
                        .into_iter()
                        .map(crate::models::MediaItem::from)
                        .collect(),
                }
            })
            .collect())
    }

    pub async fn set_thumb_path(&self, id: i64, thumb: Option<&str>) -> Result<(), AppError> {
        let _timing_step = crate::timing::Step::new("service::media::set_thumb_path");
        self.media_repo.set_thumb_path(id, thumb).await?;
        Ok(())
    }

    /// / 十一：照片的 Live Photo 伴生视频（给详情页"实况"用）。
    /// 优先使用配对的视频行（iOS 同名/内容标识配对或 Android 外置伴生视频）；
    /// 没有时再看 `live_video_path`（Android Motion Photo 从 JPEG 提取的实况视频）。
    pub async fn live_companion(
        &self,
        photo: &MediaRow,
    ) -> Result<Option<crate::models::MediaItem>, AppError> {
        let _timing_step = crate::timing::Step::new("service::media::live_companion");
        if let Some(row) = self.media_repo.live_companion(photo.id).await? {
            return Ok(Some(crate::models::MediaItem::from(row)));
        }
        if let Some(rel) = &photo.live_video_path
            && self.config.data_dir.join(rel).is_file()
        {
            let v = format!("{}-{}-{}", photo.created_at, photo.mtime, photo.file_size);
            let url = format!("/api/media/{}/live?v={v}", photo.id);
            return Ok(Some(crate::models::MediaItem {
                id: photo.id,
                kind: "video".to_string(),
                taken_at: photo.taken_at,
                duration_ms: None,
                width: None,
                height: None,
                thumb_url: None,
                file_url: url.clone(),
                view_url: url,
                view_state: "ready".to_string(),
            }));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_roundtrip() {
        let encoded = encode_cursor(1_700_000_000, 42);
        assert_eq!(encoded, "1700000000_42");
        assert_eq!(decode_cursor(&encoded).unwrap(), (1_700_000_000, 42));
    }

    #[test]
    fn cursor_negative_timestamp_roundtrip() {
        // 1970 年之前的拍摄时间理论上存在（相机时间设错），编码用 '_' 分隔不受负号影响
        let encoded = encode_cursor(-100, 7);
        assert_eq!(decode_cursor(&encoded).unwrap(), (-100, 7));
    }

    #[test]
    fn cursor_rejects_garbage() {
        assert!(decode_cursor("abc").is_err());
        assert!(decode_cursor("1_2_3").is_err());
        assert!(decode_cursor("x_y").is_err());
    }
}
