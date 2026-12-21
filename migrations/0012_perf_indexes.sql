-- 查询优化索引 + 互动孤儿数据清理触发器。

-- 缺失文件列表：只索引有缺失标记的行
CREATE INDEX IF NOT EXISTS idx_media_missing_at
    ON media (missing_at)
    WHERE missing_at IS NOT NULL AND deleted_at IS NULL;

-- 可见媒体时间轴排序（部分索引，比全表索引更小、更贴合分页查询）
CREATE INDEX IF NOT EXISTS idx_media_visible_taken
    ON media (taken_at DESC, id DESC)
    WHERE deleted_at IS NULL AND live_companion_of IS NULL;

-- 清理历史遗留的孤儿评论/回应（对应帖子或媒体已不存在）
DELETE FROM family_comment
WHERE (target_type = 'media' AND target_id NOT IN (SELECT id FROM media))
   OR (target_type = 'post' AND target_id NOT IN (SELECT id FROM post));
DELETE FROM family_reaction
WHERE (target_type = 'media' AND target_id NOT IN (SELECT id FROM media))
   OR (target_type = 'post' AND target_id NOT IN (SELECT id FROM post));

-- 媒体 / 帖子被删除时自动清理其评论与回应（family_pick 已有外键级联）
CREATE TRIGGER IF NOT EXISTS trg_media_interactions_ad AFTER DELETE ON media BEGIN
    DELETE FROM family_comment WHERE target_type = 'media' AND target_id = old.id;
    DELETE FROM family_reaction WHERE target_type = 'media' AND target_id = old.id;
END;

CREATE TRIGGER IF NOT EXISTS trg_post_interactions_ad AFTER DELETE ON post BEGIN
    DELETE FROM family_comment WHERE target_type = 'post' AND target_id = old.id;
    DELETE FROM family_reaction WHERE target_type = 'post' AND target_id = old.id;
END;
