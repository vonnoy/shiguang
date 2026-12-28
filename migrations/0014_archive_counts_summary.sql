-- 归档统计（按本地年 / 月分组计数）的预聚合表 + 触发器增量维护。
--
-- 背景（examples/bench_queries.rs，100 万条媒体实测）：
-- 0013 的表达式部分索引 idx_media_visible_archive 虽然让 GROUP BY / ORDER BY 免去临时 B 树，
-- 但 archive_counts 仍需扫描全部可见行的索引项（100 万条约 490ms），且随库增长线性变慢。
-- 这里改为维护一张最多 6 年 × 12 月（约几十行）的汇总表：查询直接读汇总表，写入时由
-- 触发器按行增量维护。排除某设备隐藏媒体时，只需在汇总值上减去该设备的隐藏条数。
--
-- 索引 idx_media_visible_archive 此后不再被任何查询使用，一并删除以节省写入开销与磁盘空间。

CREATE TABLE IF NOT EXISTS media_archive_counts (
    taken_local_year INTEGER NOT NULL,
    month            TEXT    NOT NULL,          -- '01' ~ '12'，对应 substr(taken_local_md, 1, 2)
    count            INTEGER NOT NULL,
    PRIMARY KEY (taken_local_year, month)
) WITHOUT ROWID;

-- 回填已有数据（迁移只执行一次，表此时为空）
INSERT OR IGNORE INTO media_archive_counts (taken_local_year, month, count)
SELECT taken_local_year, substr(taken_local_md, 1, 2), COUNT(*)
FROM media
WHERE deleted_at IS NULL AND live_companion_of IS NULL
  AND taken_local_year IS NOT NULL AND taken_local_md IS NOT NULL
GROUP BY taken_local_year, substr(taken_local_md, 1, 2);

-- 新增可见媒体 → 对应年月计数 +1
CREATE TRIGGER IF NOT EXISTS trg_media_archive_ai AFTER INSERT ON media
WHEN NEW.deleted_at IS NULL AND NEW.live_companion_of IS NULL
 AND NEW.taken_local_year IS NOT NULL AND NEW.taken_local_md IS NOT NULL
BEGIN
    INSERT INTO media_archive_counts (taken_local_year, month, count)
    VALUES (NEW.taken_local_year, substr(NEW.taken_local_md, 1, 2), 1)
    ON CONFLICT (taken_local_year, month) DO UPDATE SET count = count + 1;
END;

-- 更新后不再计入（软删 / 变为伴生视频 / 年月变更）→ 旧年月计数 -1
CREATE TRIGGER IF NOT EXISTS trg_media_archive_au_remove AFTER UPDATE ON media
WHEN (OLD.deleted_at IS NULL AND OLD.live_companion_of IS NULL
      AND OLD.taken_local_year IS NOT NULL AND OLD.taken_local_md IS NOT NULL)
 AND (NEW.deleted_at IS NOT NULL OR NEW.live_companion_of IS NOT NULL
      OR NEW.taken_local_year IS NOT OLD.taken_local_year
      OR substr(NEW.taken_local_md, 1, 2) IS NOT substr(OLD.taken_local_md, 1, 2))
BEGIN
    UPDATE media_archive_counts SET count = count - 1
     WHERE taken_local_year = OLD.taken_local_year
       AND month = substr(OLD.taken_local_md, 1, 2);
    DELETE FROM media_archive_counts WHERE count <= 0;
END;

-- 更新后开始计入（恢复 / 年月变更 / 不再作为伴生视频）→ 新年月计数 +1
CREATE TRIGGER IF NOT EXISTS trg_media_archive_au_add AFTER UPDATE ON media
WHEN (NEW.deleted_at IS NULL AND NEW.live_companion_of IS NULL
      AND NEW.taken_local_year IS NOT NULL AND NEW.taken_local_md IS NOT NULL)
 AND (OLD.deleted_at IS NOT NULL OR OLD.live_companion_of IS NOT NULL
      OR OLD.taken_local_year IS NOT NEW.taken_local_year
      OR substr(OLD.taken_local_md, 1, 2) IS NOT substr(NEW.taken_local_md, 1, 2))
BEGIN
    INSERT INTO media_archive_counts (taken_local_year, month, count)
    VALUES (NEW.taken_local_year, substr(NEW.taken_local_md, 1, 2), 1)
    ON CONFLICT (taken_local_year, month) DO UPDATE SET count = count + 1;
END;

-- 物理删除可见媒体 → 对应年月计数 -1
CREATE TRIGGER IF NOT EXISTS trg_media_archive_ad AFTER DELETE ON media
WHEN OLD.deleted_at IS NULL AND OLD.live_companion_of IS NULL
 AND OLD.taken_local_year IS NOT NULL AND OLD.taken_local_md IS NOT NULL
BEGIN
    UPDATE media_archive_counts SET count = count - 1
     WHERE taken_local_year = OLD.taken_local_year
       AND month = substr(OLD.taken_local_md, 1, 2);
    DELETE FROM media_archive_counts WHERE count <= 0;
END;

DROP INDEX IF EXISTS idx_media_visible_archive;
