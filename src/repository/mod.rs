//! 数据层：所有 SQL 只出现在这个目录里。

pub mod auto_collection;
pub mod auto_tag;
pub mod collection;
pub mod db;
pub mod hidden;
pub mod interaction;
pub mod media;
pub mod post;
pub mod tag;
pub mod trash;

/// 动态拼接 SQL 时用的绑定值（整数 / 文本混用，比如"排除某设备的隐藏媒体"要绑 viewer_id 文本）。
#[derive(Debug, Clone)]
pub enum SqlBind {
    Int(i64),
    Text(String),
}

/// 把条件片段 + 绑定值追加到 WHERE（自动处理第一个条件要不要加 WHERE）。
pub fn apply_filter(
    sql: &mut String,
    binds: &mut Vec<SqlBind>,
    condition: Option<(String, Vec<i64>)>,
) {
    if let Some((cond, values)) = condition {
        sql.push_str(" WHERE ");
        sql.push_str(&cond);
        for v in values {
            binds.push(SqlBind::Int(v));
        }
    }
}

/// "排除该设备隐藏的媒体"这个 WHERE 片段（列名默认 id，可传前缀如 "m.id"）。
pub fn not_hidden_condition(id_col: &str) -> String {
    format!("{id_col} NOT IN (SELECT media_id FROM hidden_media WHERE viewer_id = ?)")
}

/// 对外可见媒体的 WHERE 片段（未进回收站 + 不是 Live Photo 的伴生视频）。
/// prefix 传列前缀（如 "" 或 "m."），注意带前缀时表别名要对应。
pub fn visible_media_condition(prefix: &str) -> String {
    format!("{prefix}deleted_at IS NULL AND {prefix}live_companion_of IS NULL")
}

/// 混合流每一路（媒体路 / 帖子路）的游标过滤条件。
/// 两路各自用自己的排序键过滤（媒体 = taken_at，帖子 = sort_ts），归并在业务层做，不在 SQL 里硬拼。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFilter {
    /// 第一页，不过滤
    None,
    /// 倒序：key < ts，或 key = ts 且 id < id（id 为 None 时只要求 key < ts）
    DescLt { ts: i64, id: Option<i64> },
    /// 倒序：key < ts，或 key = ts 且 id <= id（取锚点那一行本身时用）
    DescLe { ts: i64, id: i64 },
    /// 倒序：key <= ts（同一秒里排在游标后面的另一路条目也要取到）
    DescLeTs(i64),
    /// 正序：key > ts，或 key = ts 且 id > id
    AscGt { ts: i64, id: Option<i64> },
    /// 正序：key >= ts
    AscGeTs(i64),
}

/// 把 StreamFilter 翻成 WHERE 片段 + 绑定参数（列名由调用方给出，如 "taken_at" / "sort_ts"）。
///
/// 带 id 的条件用 SQLite 行值比较 `(col, id) < (?, ?)` 而不是 `col < ? OR (col = ? AND id < ?)`：
/// 二者语义相同（字典序比较，两列都非空），但行值写法能让查询规划器把复合索引
/// `(taken_at DESC, id DESC)` 当作范围查找（SEARCH ... (taken_at<?)），而不是整段扫描。
pub fn filter_condition(filter: StreamFilter, col: &str) -> Option<(String, Vec<i64>)> {
    match filter {
        StreamFilter::None => None,
        StreamFilter::DescLt { ts, id: Some(id) } => {
            Some((format!("({col}, id) < (?, ?)"), vec![ts, id]))
        }
        StreamFilter::DescLt { ts, id: None } => Some((format!("{col} < ?"), vec![ts])),
        StreamFilter::DescLe { ts, id } => Some((format!("({col}, id) <= (?, ?)"), vec![ts, id])),
        StreamFilter::DescLeTs(ts) => Some((format!("{col} <= ?"), vec![ts])),
        StreamFilter::AscGt { ts, id: Some(id) } => {
            Some((format!("({col}, id) > (?, ?)"), vec![ts, id]))
        }
        StreamFilter::AscGt { ts, id: None } => Some((format!("{col} > ?"), vec![ts])),
        StreamFilter::AscGeTs(ts) => Some((format!("{col} >= ?"), vec![ts])),
    }
}
