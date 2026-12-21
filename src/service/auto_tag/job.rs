//! 自动打标任务执行：单张媒体处理、事件标签同步、清理空自动标签、候选地点与一键清除。

use std::collections::{HashMap, HashSet};

use super::*;
use crate::error::AppError;
use crate::models::{ClearAutoTagsResponse, Place, PlaceCandidate};
use crate::repository::auto_tag::MediaAutoState;
use crate::repository::tag::TagRow;
use crate::service::auto_collection::MIN_CLUSTER;
use crate::service::metadata;

// ---------- 一键清除所有自动标签 ----------

impl AutoTagService {
    /// 后台：候选地点列表（带"已是现有地点"标记）。
    pub async fn place_candidates(&self) -> Result<Vec<PlaceCandidate>, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_tag::job::place_candidates");
        let points = self.auto_tag_repo.gps_points().await?;
        let (places, _) = load_places(&self.config.data_dir).unwrap_or_default();
        let mut out = cluster_points(&points);
        for c in &mut out {
            c.existing_place = nearest_place(&places, c.lat, c.lon).map(|p| p.name.clone());
        }
        Ok(out)
    }

    /// 清掉所有自动打标成果：media_tag 里 source='auto' 的关联、media_auto_tag 断点记录、
    /// 以及没有手动关联保留下来的自动标签（连同 collection_meta）。
    pub async fn clear_auto_tags(&self) -> Result<ClearAutoTagsResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_tag::job::clear_auto_tags");
        let removed_links = self.auto_tag_repo.clear_all_auto_links().await?;
        let removed_media_records = self.auto_tag_repo.clear_media_auto_tag().await?;
        let removed_tags = self.cleanup_empty_auto_tags().await?;
        Ok(ClearAutoTagsResponse {
            removed_links,
            removed_media_records,
            removed_tags,
        })
    }

    pub(super) async fn run_job(&self) -> anyhow::Result<()> {
        let _timing_step = crate::timing::Step::new("service::auto_tag::job::run_job");
        let (places, places_fp) = load_places(&self.config.data_dir)?;

        let rows = self.auto_tag_repo.list_media_states().await?;
        let all_count = rows.len();
        let needs: Vec<MediaAutoState> = rows
            .into_iter()
            .filter(|r| {
                let sig = media_sig(r.mtime, r.file_size, &places_fp);
                r.gps_checked == 0 || r.auto_sig.as_deref() != Some(sig.as_str())
            })
            .collect();
        {
            let mut st = self.lock_status();
            st.total = needs.len();
            st.skipped = all_count - needs.len();
        }

        for row in &needs {
            {
                let mut st = self.lock_status();
                st.current = Some(row.path.clone());
            }
            let tagged = self
                .process_one(row, &places, &places_fp, Utc::now().timestamp())
                .await?;
            let mut st = self.lock_status();
            st.processed += 1;
            if tagged {
                st.tagged += 1;
            }
        }

        // 全局事件聚类：同天 + 同地点 ≥ MIN_CLUSTER
        let events = self.sync_event_tags().await?;
        // 清掉没有任何关联的自动标签（例如地点映射表改了，旧地点标签下已没有媒体）
        self.cleanup_empty_auto_tags().await?;
        {
            let mut st = self.lock_status();
            st.events = events;
        }
        Ok(())
    }

    /// 处理一张媒体：必要时补读 EXIF GPS → 匹配地点 → 维护 location 自动标签 → 写断点。
    /// 返回这张媒体本次是否新增了自动标签关联。
    async fn process_one(
        &self,
        row: &MediaAutoState,
        places: &[Place],
        places_fp: &str,
        now: i64,
    ) -> Result<bool, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_tag::job::process_one");
        let mut lat = row.gps_lat;
        let mut lon = row.gps_lon;
        if row.gps_checked == 0 {
            // 之前入库的老照片：补读一次 EXIF GPS
            if row.kind == "photo" {
                let abs = self.config.media_dir.join(&row.path);
                if let Some(g) = tokio::task::spawn_blocking(move || metadata::read_gps(&abs))
                    .await
                    .ok()
                    .flatten()
                {
                    lat = Some(g.lat);
                    lon = Some(g.lon);
                }
            }
            self.media_repo.set_gps(row.id, lat, lon).await?;
        }

        let desired_tag_id = match (lat, lon) {
            (Some(la), Some(lo)) => match nearest_place(places, la, lo) {
                Some(p) => {
                    let (tag, _) = self
                        .tag_repo
                        .upsert_tag_with_auto("location", &p.name, true)
                        .await?;
                    Some(tag.id)
                }
                None => None,
            },
            _ => None,
        };

        // 上次由任务写入的地点标签（places.json 变了可能不再匹配）
        let prev_ids: Vec<i64> = row
            .auto_applied
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        for old_id in prev_ids {
            if Some(old_id) != desired_tag_id {
                self.auto_tag_repo
                    .remove_auto_media_tag(row.id, old_id)
                    .await?;
            }
        }

        let mut added = false;
        if let Some(tag_id) = desired_tag_id {
            added = self
                .auto_tag_repo
                .insert_media_tag(row.id, tag_id, "auto")
                .await?;
        }

        let applied: Vec<i64> = desired_tag_id.into_iter().collect();
        let applied_json = serde_json::to_string(&applied).unwrap_or_else(|_| "[]".to_string());
        let sig = media_sig(row.mtime, row.file_size, places_fp);
        self.auto_tag_repo
            .upsert_media_auto_tag(row.id, &sig, &applied_json, now)
            .await?;
        Ok(added)
    }

    /// 同步"同天同地点"事件标签（dimension = event）。
    ///
    /// - 每个簇生成/复用一个事件标签（新建的带 auto = 1），把它下面的 auto 关联重建成簇内媒体
    /// - 不再成立的簇：清掉 auto 关联（手动关联保留）
    ///
    /// 返回当前有效事件簇数量。
    pub async fn sync_event_tags(&self) -> Result<usize, AppError> {
        let _timing_step = crate::timing::Step::new("service::auto_tag::job::sync_event_tags");
        let clusters = self
            .auto_tag_repo
            .location_day_clusters(MIN_CLUSTER)
            .await?;
        let mut desired: Vec<(String, Vec<i64>)> = Vec::new();
        for c in clusters {
            let Some(label) = event_label(&c.location, c.year, &c.md) else {
                continue;
            };
            let ids = self
                .auto_tag_repo
                .media_ids_for_location_day(c.tag_id, c.year, &c.md)
                .await?;
            if ids.len() < MIN_CLUSTER as usize {
                continue;
            }
            desired.push((label, ids));
        }
        let desired_map: HashMap<&str, &Vec<i64>> = desired
            .iter()
            .map(|(label, ids)| (label.as_str(), ids))
            .collect();

        // 需要同步的既有事件标签：系统自动创建的 + 带自动关联的同名手动标签
        let mut managed: HashMap<i64, TagRow> = HashMap::new();
        for t in self.auto_tag_repo.list_auto_tags("event").await? {
            managed.insert(t.id, t);
        }
        for t in self
            .auto_tag_repo
            .list_tags_with_auto_links("event")
            .await?
        {
            managed.entry(t.id).or_insert(t);
        }
        let mut synced_labels: HashSet<String> = HashSet::new();
        for tag in managed.values() {
            self.auto_tag_repo.clear_auto_links(tag.id).await?;
            if let Some(ids) = desired_map.get(tag.value.as_str()) {
                for id in ids.iter() {
                    self.auto_tag_repo
                        .insert_media_tag(*id, tag.id, "auto")
                        .await?;
                }
                synced_labels.insert(tag.value.clone());
            }
        }

        // 新出现的簇：upsert 事件标签（同名手动标签保留原来的 auto 标记）
        for (label, ids) in &desired {
            if synced_labels.contains(label) {
                continue;
            }
            let (tag, _created) = self
                .tag_repo
                .upsert_tag_with_auto("event", label, true)
                .await?;
            self.auto_tag_repo.clear_auto_links(tag.id).await?;
            for id in ids {
                self.auto_tag_repo
                    .insert_media_tag(*id, tag.id, "auto")
                    .await?;
            }
        }

        Ok(desired.len())
    }

    /// 清理没有任何媒体关联的自动标签（连同它的 collection_meta）。返回清掉的数量。
    pub async fn cleanup_empty_auto_tags(&self) -> Result<usize, AppError> {
        let _timing_step =
            crate::timing::Step::new("service::auto_tag::job::cleanup_empty_auto_tags");
        let empties = self.auto_tag_repo.list_empty_auto_tags().await?;
        let n = empties.len();
        for tag in empties {
            self.collection_repo
                .delete_meta(&tag.dimension, &tag.value)
                .await?;
            self.tag_repo.delete_tag(tag.id).await?;
        }
        Ok(n)
    }
}
