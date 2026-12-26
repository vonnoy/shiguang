-- 归档统计（按本地年 / 月分组计数）的「可见媒体」表达式部分索引。
--
-- 背景（examples/bench_queries.rs，10 万条媒体实测）：
-- 查询带 `deleted_at IS NULL AND live_companion_of IS NULL` 时，SQLite 查询规划器会优先选
-- `idx_media_live_companion (live_companion_of=?)` 并 `USE TEMP B-TREE FOR GROUP BY`（约 75ms）。
-- 该表达式部分索引与 GROUP BY / ORDER BY 的表达式完全一致，可让分组与排序直接走索引顺序。
-- 时间轴排序用的 `idx_media_visible_taken` 已由 0012 创建，这里不重复创建。

CREATE INDEX IF NOT EXISTS idx_media_visible_archive
    ON media (taken_local_year, substr(taken_local_md, 1, 2))
    WHERE deleted_at IS NULL AND live_companion_of IS NULL;

-- 「今天新增」横幅：入库时间范围查询（WHERE created_at >= ? AND created_at < ?）
CREATE INDEX IF NOT EXISTS idx_media_visible_created_at
    ON media (created_at)
    WHERE deleted_at IS NULL AND live_companion_of IS NULL;
