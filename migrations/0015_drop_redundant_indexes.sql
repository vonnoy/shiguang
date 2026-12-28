-- 清理冗余索引（EXPLAIN QUERY PLAN 验证移除后查询计划不变）：
-- 1) idx_media_tag_tag(tag_id) 已被 idx_media_tag_source(tag_id, source) 的最左前缀完全覆盖；
-- 2) idx_media_taken_at(taken_at DESC, id DESC) 与 idx_media_visible_taken（同列部分索引）重复：
--    所有按 taken_at 排序的可见媒体查询都带 deleted_at IS NULL AND live_companion_of IS NULL，
--    时间轴主查询使用 INDEXED BY idx_media_visible_taken；
-- 3) idx_media_created_at(created_at) 与 idx_media_visible_created_at（同列部分索引）重复，
--    唯一按 created_at 过滤的 paths_created_between 已 INDEXED BY 部分索引。
DROP INDEX IF EXISTS idx_media_tag_tag;
DROP INDEX IF EXISTS idx_media_taken_at;
DROP INDEX IF EXISTS idx_media_created_at;
