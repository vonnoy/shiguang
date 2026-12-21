-- 阶段五：设备维度隐藏 + 自动合集。

-- 浏览者隐藏的媒体：按设备（viewer_id）隔离，不删原文件。
-- 同一设备对同一张媒体只保留一条记录（再次隐藏会更新原因和时间）。
CREATE TABLE hidden_media (
    viewer_id TEXT    NOT NULL,
    media_id  INTEGER NOT NULL REFERENCES media (id) ON DELETE CASCADE,
    hidden_at INTEGER NOT NULL,                          -- UTC Unix 秒
    reason    TEXT    NOT NULL CHECK (reason IN ('duplicate', 'ugly', 'private')),
    PRIMARY KEY (viewer_id, media_id)
);
CREATE INDEX idx_hidden_media_media ON hidden_media (media_id);

-- 自动合集：由标签 + 拍摄时间聚类出来，整理者可以"固定"（即使聚类消失也保留）或"忽略"（不再展示）。
-- 浏览者看到的是"自动生成"的合集，不需要知道规则。
CREATE TABLE auto_collection (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    kind            TEXT    NOT NULL,                 -- location_month | event
    label           TEXT    NOT NULL,                 -- 展示名，如"客厅 · 2025年12月"
    description     TEXT    NOT NULL DEFAULT '',
    media_ids_json  TEXT    NOT NULL DEFAULT '[]',    -- 有序媒体 id（新的在前）
    pinned          INTEGER NOT NULL DEFAULT 0,       -- 整理者固定
    ignored         INTEGER NOT NULL DEFAULT 0,       -- 整理者忽略
    updated_at      INTEGER NOT NULL,
    UNIQUE (kind, label)
);
