//! 浏览者搜索：合集、自动合集与已发布帖子，按设备排除隐藏媒体。

use std::sync::Arc;

use crate::error::AppError;
use crate::models::SearchResponse;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::collection::CollectionService;
use crate::service::post::PostService;

/// 每组最多返回几条
pub const SEARCH_GROUP_LIMIT: usize = 8;

/// 把用户输入里的 LIKE 通配符转义掉（配合 ESCAPE '\'）。
pub fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 浏览者搜索服务。
pub struct SearchService {
    collection_service: Arc<CollectionService>,
    post_service: Arc<PostService>,
    auto_collection_service: Arc<AutoCollectionService>,
}

impl SearchService {
    pub fn new(
        collection_service: Arc<CollectionService>,
        post_service: Arc<PostService>,
        auto_collection_service: Arc<AutoCollectionService>,
    ) -> Self {
        Self {
            collection_service,
            post_service,
            auto_collection_service,
        }
    }

    /// 浏览者搜索：q 为空返回空结果（不报错，方便前端输入时防抖调用）。
    pub async fn search(
        &self,
        raw_q: &str,
        viewer: Option<&str>,
        now: i64,
    ) -> Result<SearchResponse, AppError> {
        let _timing_step = crate::timing::Step::new("service::search::search");
        let q = raw_q.trim();
        if q.is_empty() {
            return Ok(SearchResponse {
                collections: Vec::new(),
                auto_collections: Vec::new(),
                posts: Vec::new(),
            });
        }
        if q.chars().count() > 100 {
            return Err(AppError::BadRequest("搜索词最多 100 个字".to_string()));
        }
        let lower = q.to_lowercase();

        let collections = self
            .collection_service
            .search_summaries(&lower, viewer, SEARCH_GROUP_LIMIT)
            .await?;

        let like = format!("%{}%", escape_like(q));
        let posts = if q.chars().count() >= 3 {
            let match_query = crate::service::collection::fts_phrase(&q.to_lowercase());
            match self
                .post_service
                .search_published_cards_fts(&match_query, SEARCH_GROUP_LIMIT as i64, now, viewer)
                .await
            {
                Ok(cards) => cards,
                Err(err) => {
                    tracing::debug!(error = %err, "FTS 搜索失败，回退 LIKE");
                    self.post_service
                        .search_published_cards(&like, SEARCH_GROUP_LIMIT as i64, now, viewer)
                        .await?
                }
            }
        } else {
            self.post_service
                .search_published_cards(&like, SEARCH_GROUP_LIMIT as i64, now, viewer)
                .await?
        };

        let mut auto_collections = Vec::new();
        for c in self
            .auto_collection_service
            .list_for_viewer(viewer, now)
            .await?
        {
            if c.label.to_lowercase().contains(&lower)
                || c.description.to_lowercase().contains(&lower)
            {
                auto_collections.push(c);
                if auto_collections.len() >= SEARCH_GROUP_LIMIT {
                    break;
                }
            }
        }

        Ok(SearchResponse {
            collections,
            auto_collections,
            posts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_wildcards() {
        assert_eq!(escape_like("100%_a\\b"), "100\\%\\_a\\\\b");
        assert_eq!(escape_like("小猫"), "小猫");
    }
}
