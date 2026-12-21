-- 阶段七：导入可靠 + 回看率 + 整理者省心与安全。
--
-- 1) Live Photo：伴生视频行（如 IMG_0001.MOV）指向主照片（IMG_0001.HEIC/JPG）。
--    所有浏览/整理列表默认排除 live_companion_of IS NOT NULL 的行；删除照片时级联删除。
-- 2) 浏览器显示代理缓存（HEIC→JPEG / HEVC→H.264 MP4）：proxy_path 相对 data_dir。
-- 3) 视频编码信息：判断浏览器能不能直接播（h264 + aac/mp3 才算兼容）。
-- 4) 回收站：deleted_at 软删；trash_path 是原文件移到 data_dir 下的相对路径；
--    保留期内可恢复，超期后台任务彻底清理。
-- 5) 缺失文件巡检：missing_at 标记「库里有、磁盘上找不到」的媒体（只标记，不自动删）。

ALTER TABLE media ADD COLUMN live_companion_of INTEGER REFERENCES media (id) ON DELETE CASCADE;
ALTER TABLE media ADD COLUMN proxy_path TEXT;
ALTER TABLE media ADD COLUMN video_codec TEXT;
ALTER TABLE media ADD COLUMN audio_codec TEXT;
ALTER TABLE media ADD COLUMN deleted_at INTEGER;
ALTER TABLE media ADD COLUMN trash_path TEXT;
ALTER TABLE media ADD COLUMN missing_at INTEGER;

CREATE INDEX idx_media_deleted_at ON media (deleted_at);
CREATE INDEX idx_media_live_companion ON media (live_companion_of);
