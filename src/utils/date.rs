//! 本地日期换算：把 UTC Unix 秒转成服务器本地的 (月-日 "MM-DD", 年)。
//!
//! 媒体扫描（`taken_local_md` / `taken_local_year`）与帖子发布（`published_local_md` /
//! `published_local_year`，供「那年今日」匹配）共用同一套换算，避免两处实现漂移。

use chrono::{DateTime, Datelike, Local};

/// 时间戳 → 本地 (月-日 "MM-DD", 年)。非法时间戳回落 `("01-01", 1970)`。
pub fn local_md_year(ts: i64) -> (String, i64) {
    match DateTime::from_timestamp(ts, 0) {
        Some(utc) => {
            let local = utc.with_timezone(&Local);
            (
                format!("{:02}-{:02}", local.month(), local.day()),
                local.year() as i64,
            )
        }
        None => ("01-01".to_string(), 1970),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_md_year_uses_server_timezone() {
        let ts = 1_714_564_800; // 2024-05-01T12:00:00Z
        let expected = DateTime::from_timestamp(ts, 0)
            .unwrap()
            .with_timezone(&Local);
        let (md, year) = local_md_year(ts);
        assert_eq!(md, expected.format("%m-%d").to_string());
        assert_eq!(year, expected.year() as i64);
    }

    #[test]
    fn invalid_timestamp_falls_back() {
        assert_eq!(local_md_year(i64::MAX), ("01-01".to_string(), 1970));
    }
}
