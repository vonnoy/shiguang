-- 优化：内容哈希（重复检测 / 秒传）与 FTS5 全文搜索（帖子、标签、合集简介）。
ALTER TABLE media ADD COLUMN content_hash TEXT;
CREATE INDEX IF NOT EXISTS idx_media_content_hash ON media (content_hash);

-- 帖子全文索引（标题 + 正文），trigram 支持中文子串搜索。
CREATE VIRTUAL TABLE post_fts USING fts5(
    title,
    body,
    content='post',
    content_rowid='id',
    tokenize='trigram'
);
INSERT INTO post_fts(post_fts) VALUES('rebuild');

CREATE TRIGGER post_fts_ai AFTER INSERT ON post BEGIN
    INSERT INTO post_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
END;
CREATE TRIGGER post_fts_ad AFTER DELETE ON post BEGIN
    INSERT INTO post_fts(post_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
END;
CREATE TRIGGER post_fts_au AFTER UPDATE OF title, body ON post BEGIN
    INSERT INTO post_fts(post_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
    INSERT INTO post_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
END;

-- 标签名全文索引，rowid 与 tag.id 一致。
CREATE VIRTUAL TABLE tag_fts USING fts5(value, tokenize='trigram');
INSERT INTO tag_fts(rowid, value) SELECT id, value FROM tag;

CREATE TRIGGER tag_fts_ai AFTER INSERT ON tag BEGIN
    INSERT INTO tag_fts(rowid, value) VALUES (new.id, new.value);
END;
CREATE TRIGGER tag_fts_ad AFTER DELETE ON tag BEGIN
    DELETE FROM tag_fts WHERE rowid = old.id;
END;
CREATE TRIGGER tag_fts_au AFTER UPDATE OF value ON tag BEGIN
    DELETE FROM tag_fts WHERE rowid = old.id;
    INSERT INTO tag_fts(rowid, value) VALUES (new.id, new.value);
END;

-- 合集简介全文索引（dimension + value 作为外部键保留）。
CREATE VIRTUAL TABLE collection_meta_fts USING fts5(
    dimension UNINDEXED,
    value,
    description,
    tokenize='trigram'
);
INSERT INTO collection_meta_fts(dimension, value, description)
    SELECT dimension, value, description FROM collection_meta;

CREATE TRIGGER collection_meta_fts_ai AFTER INSERT ON collection_meta BEGIN
    INSERT INTO collection_meta_fts(dimension, value, description)
    VALUES (new.dimension, new.value, new.description);
END;
CREATE TRIGGER collection_meta_fts_ad AFTER DELETE ON collection_meta BEGIN
    DELETE FROM collection_meta_fts
    WHERE dimension = old.dimension AND value = old.value;
END;
CREATE TRIGGER collection_meta_fts_au AFTER UPDATE ON collection_meta BEGIN
    DELETE FROM collection_meta_fts
    WHERE dimension = old.dimension AND value = old.value;
    INSERT INTO collection_meta_fts(dimension, value, description)
    VALUES (new.dimension, new.value, new.description);
END;
