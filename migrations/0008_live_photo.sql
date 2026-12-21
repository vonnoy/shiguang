-- 阶段十一：Live Photo 扩展。
-- iOS Live Photo 继续使用 media.live_companion_of 的伴生视频行；
-- Android Motion Photo（JPEG 末尾内嵌 MP4）在扫描时提取到 data_dir/live/{photo_id}.mp4，
-- 路径记录在 live_video_path（相对 data_dir）；live_checked=1 表示这张照片已经检查过内嵌实况。
ALTER TABLE media ADD COLUMN live_video_path TEXT;
ALTER TABLE media ADD COLUMN live_checked INTEGER NOT NULL DEFAULT 0;
