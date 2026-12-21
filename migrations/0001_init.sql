-- 阶段一：媒体表。照片和视频统一一张表，kind 区分。
CREATE TABLE media (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    path            TEXT    NOT NULL UNIQUE,          -- 相对媒体目录的路径，统一用 / 分隔
    kind            TEXT    NOT NULL CHECK (kind IN ('photo', 'video')),
    taken_at        INTEGER NOT NULL,                 -- 拍摄时间：UTC Unix 秒
    taken_at_source TEXT    NOT NULL DEFAULT 'mtime'  -- exif | video_meta | mtime
                    CHECK (taken_at_source IN ('exif', 'video_meta', 'mtime')),
    duration_ms     INTEGER,                          -- 仅视频：时长（毫秒）
    width           INTEGER,                          -- 显示宽度（照片已按 EXIF 方向校正）
    height          INTEGER,                          -- 显示高度
    file_size       INTEGER NOT NULL DEFAULT 0,       -- 字节；和 mtime 一起用于判断文件是否变化
    mtime           INTEGER NOT NULL DEFAULT 0,       -- 文件修改时间：UTC Unix 秒
    thumb_path      TEXT,                             -- 相对数据目录；NULL 表示缩略图还没生成好
    reviewed        INTEGER NOT NULL DEFAULT 0,       -- 整理者是否已整理过（阶段三起用）
    created_at      INTEGER NOT NULL                  -- 入库时间：UTC Unix 秒
);

-- 时间轴游标分页：ORDER BY taken_at DESC, id DESC；正序也是同一索引反向扫
CREATE INDEX idx_media_taken_at ON media (taken_at DESC, id DESC);
