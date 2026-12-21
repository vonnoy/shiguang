-- 阶段三：合集 + 整理者打标。
-- 合集不建新表：合集 = tag + media_tag 聚合出来的视图，再叠加 collection_meta（简介 + 置顶图）。

-- 标签：dimension + value。dimension 固定四类：地点/主题/人物/事件
CREATE TABLE tag (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    dimension  TEXT NOT NULL CHECK (dimension IN ('location', 'subject', 'person', 'event')),
    value      TEXT NOT NULL,
    created_at INTEGER NOT NULL, -- UTC Unix 秒
    UNIQUE (dimension, value)
);

-- 媒体 ↔ 标签 多对多
CREATE TABLE media_tag (
    media_id INTEGER NOT NULL REFERENCES media (id) ON DELETE CASCADE,
    tag_id   INTEGER NOT NULL REFERENCES tag (id) ON DELETE CASCADE,
    PRIMARY KEY (media_id, tag_id)
);
CREATE INDEX idx_media_tag_tag ON media_tag (tag_id);

-- 合集叠加信息：一句简介 + 置顶媒体 id 列表（JSON 数组，顺序即置顶顺序，最多 3 张）
CREATE TABLE collection_meta (
    dimension             TEXT NOT NULL,
    value                 TEXT NOT NULL,
    description           TEXT NOT NULL DEFAULT '',
    pinned_media_ids_json TEXT NOT NULL DEFAULT '[]',
    updated_at            INTEGER NOT NULL,
    PRIMARY KEY (dimension, value)
);
