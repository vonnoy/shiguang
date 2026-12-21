-- 家庭互动（评论/回应/片单）与相似照片感知哈希。
ALTER TABLE media ADD COLUMN perceptual_hash TEXT;
CREATE INDEX IF NOT EXISTS idx_media_perceptual_hash ON media (perceptual_hash);

CREATE TABLE family_comment (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    target_type TEXT NOT NULL CHECK (target_type IN ('post', 'media')),
    target_id   INTEGER NOT NULL,
    author      TEXT NOT NULL,
    body        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_family_comment_target ON family_comment (target_type, target_id, id DESC);

CREATE TABLE family_reaction (
    target_type TEXT NOT NULL CHECK (target_type IN ('post', 'media')),
    target_id   INTEGER NOT NULL,
    emoji       TEXT NOT NULL,
    viewer_id   TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (target_type, target_id, emoji, viewer_id)
);

CREATE TABLE family_pick (
    media_id   INTEGER PRIMARY KEY REFERENCES media (id) ON DELETE CASCADE,
    added_by   TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
