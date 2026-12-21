-- 阶段二：为"今天 / 那年今日"准备本地日期列。
--
-- 为什么不在查询时现算 strftime('%m-%d', taken_at, 'unixepoch', 'localtime')：
-- 1) 带 'localtime' 的表达式依赖服务器时区且 SQLite 视为非确定性，不能建表达式索引；
-- 2) 全表扫描在媒体多了以后会慢。
-- 所以入库时用 chrono::Local 把拍摄时间换算成"本地月-日"和"本地年"存下来，查询直接走索引。
ALTER TABLE media ADD COLUMN taken_local_md TEXT;    -- 'MM-DD'（本地时区）
ALTER TABLE media ADD COLUMN taken_local_year INTEGER; -- 本地年份，如 2023

-- 回填阶段一已经入库的数据（用 SQLite 的 localtime，和入库时 chrono::Local 结果一致）
UPDATE media SET
    taken_local_md   = strftime('%m-%d', taken_at, 'unixepoch', 'localtime'),
    taken_local_year = CAST(strftime('%Y', taken_at, 'unixepoch', 'localtime') AS INTEGER);

-- "那年今日"：WHERE taken_local_md = ? AND taken_local_year < ? GROUP BY taken_local_year
CREATE INDEX idx_media_local_md ON media (taken_local_md, taken_local_year);

-- 新入库横幅：按入库时间 created_at 统计"今天新增"
CREATE INDEX idx_media_created_at ON media (created_at);
