-- 阶段六：自动打标（EXIF GPS → 地点标签、同天同地点 → 事件标签、标签合并）。
--
-- 设计：
-- 1) GPS 坐标存在 media 上（照片扫描时直接解析；阶段六之前入库的行 gps_checked = 0，
--    自动打标任务会补读 EXIF GPS）。
-- 2) media_tag.source 区分 手动打标 manual / 自动打标 auto：自动打标只清理自己写入的
--    auto 关联，整理者手动打的标签不会被覆盖或删掉。
-- 3) tag.auto = 1 表示系统创建/管理的标签（目前是自动事件标签；自动创建的地点标签也会标上，
--    方便后台显示"自动"标记，但任务只会清理没有任何关联的自动标签）。
-- 4) media_auto_tag 是自动打标任务的断点记录：每张媒体处理完写一行（文件签名 + 地点映射表指纹），
--    下次启动只处理签名变了的媒体，天然断点续跑。

ALTER TABLE media ADD COLUMN gps_lat REAL;
ALTER TABLE media ADD COLUMN gps_lon REAL;
ALTER TABLE media ADD COLUMN gps_checked INTEGER NOT NULL DEFAULT 0;

ALTER TABLE media_tag ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'
    CHECK (source IN ('manual', 'auto'));

ALTER TABLE tag ADD COLUMN auto INTEGER NOT NULL DEFAULT 0;

CREATE TABLE media_auto_tag (
    media_id     INTEGER PRIMARY KEY REFERENCES media (id) ON DELETE CASCADE,
    sig          TEXT    NOT NULL,               -- 文件 mtime:size + places.json 指纹
    processed_at INTEGER NOT NULL,               -- UTC Unix 秒
    applied_json TEXT    NOT NULL DEFAULT '[]'   -- 任务写入这张媒体的地点标签 id 列表
);

-- 自动事件聚类：按（地点标签 × 本地拍摄日）分组
CREATE INDEX idx_media_tag_source ON media_tag (tag_id, source);
