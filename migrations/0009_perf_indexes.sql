-- 待整理队列查询索引（reviewed = 0 的未删除媒体，按拍摄日倒序）。
CREATE INDEX IF NOT EXISTS idx_media_pending_review
    ON media (taken_local_year DESC, taken_local_md DESC)
    WHERE reviewed = 0 AND deleted_at IS NULL AND live_companion_of IS NULL;
