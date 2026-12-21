-- 阶段四：帖子 + 草稿态 + 精选 + 混合流。
-- 帖子可以引用任意数量、任意类型的媒体（纯图 / 纯视频 / 混排都是同一张 post_media 表）；
-- 同一媒体也可以出现在多篇帖子里（post_media 主键是 post_id + media_id）。

CREATE TABLE post (
    id                   INTEGER PRIMARY KEY AUTOINCREMENT,
    title                TEXT    NOT NULL DEFAULT '',
    body                 TEXT    NOT NULL DEFAULT '',
    status               TEXT    NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published')),
    published_at         INTEGER,                       -- 发布时间：UTC Unix 秒；草稿为 NULL
    published_local_md   TEXT,                          -- 发布时间的本地月-日 "MM-DD"（"那年今日"匹配帖子用）
    published_local_year INTEGER,                       -- 发布时间的本地年份
    cover_media_id       INTEGER REFERENCES media (id) ON DELETE SET NULL,
    taken_from           INTEGER,                       -- 帖子内媒体的最早拍摄时间（UTC Unix 秒）
    taken_to             INTEGER,                       -- 最晚拍摄时间（由它和 taken_from 生成"拍摄于 X 年 X 月"）
    featured             INTEGER NOT NULL DEFAULT 0,    -- 精选：在混合流里按 3 天周期复现、不沉底
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);

-- 混合流帖子路：只查已发布，按发布时间倒序（精选帖在 SQL 里换算成"有效排序时间"）
CREATE INDEX idx_post_status_published ON post (status, published_at DESC, id DESC);

-- "那年今日"按发布日匹配往年帖子的索引
CREATE INDEX idx_post_published_md ON post (published_local_md, published_local_year);

-- 帖子内媒体的有序多对多
CREATE TABLE post_media (
    post_id  INTEGER NOT NULL REFERENCES post (id) ON DELETE CASCADE,
    media_id INTEGER NOT NULL REFERENCES media (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,                          -- 帖子详情里按这个顺序播放
    PRIMARY KEY (post_id, media_id)
);

CREATE INDEX idx_post_media_pos ON post_media (post_id, position);
-- 媒体详情页/混合流媒体卡片：反查这张媒体出现在哪些帖子里
CREATE INDEX idx_post_media_media ON post_media (media_id);
