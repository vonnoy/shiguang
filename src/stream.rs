//! HTTP Range 请求头解析：返回单段字节范围，供视频 206 响应使用。

/// 解析单段 Range 请求头（RFC 9110 §14.1.2）。
///
/// - `Ok(None)`：没有 Range / 非 bytes / 多段 Range（走 200 整个文件）
/// - `Ok(Some((start, end)))`：合法闭区间（走 206）
/// - `Err(RangeError)`：范围无法满足（走 416）
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid range")]
pub struct RangeError;

pub fn parse_range(header_value: &str, len: u64) -> Result<Option<(u64, u64)>, RangeError> {
    let value = header_value.trim();
    let Some(spec) = value.strip_prefix("bytes=") else {
        return Ok(None); // 不认识的单位，按 RFC 可以忽略
    };
    if spec.contains(',') {
        return Ok(None); // 多段 Range：忽略，直接回整个文件
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return Ok(None);
    };
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() && end_s.is_empty() {
        return Ok(None);
    }
    if len == 0 {
        return Err(RangeError);
    }

    if start_s.is_empty() {
        // bytes=-N：最后 N 个字节
        let Ok(suffix) = end_s.parse::<u64>() else {
            return Ok(None);
        };
        if suffix == 0 {
            return Err(RangeError);
        }
        let start = len.saturating_sub(suffix);
        return Ok(Some((start, len - 1)));
    }

    let Ok(start) = start_s.parse::<u64>() else {
        return Ok(None);
    };
    if start >= len {
        return Err(RangeError);
    }
    let end = if end_s.is_empty() {
        len - 1
    } else {
        let Ok(e) = end_s.parse::<u64>() else {
            return Ok(None);
        };
        if e < start {
            return Ok(None);
        }
        e.min(len - 1) // end 超过文件尾按文件尾截断（RFC 要求）
    };
    Ok(Some((start, end)))
}

#[cfg(test)]
mod tests {
    use super::{RangeError, parse_range};

    #[test]
    fn full_and_open_ended() {
        assert_eq!(parse_range("bytes=0-99", 1000), Ok(Some((0, 99))));
        assert_eq!(parse_range("bytes=500-", 1000), Ok(Some((500, 999))));
        // end 超出文件大小 → 截断到 len-1
        assert_eq!(parse_range("bytes=990-5000", 1000), Ok(Some((990, 999))));
        // 单个字节
        assert_eq!(parse_range("bytes=5-5", 10), Ok(Some((5, 5))));
    }

    #[test]
    fn suffix_range() {
        assert_eq!(parse_range("bytes=-100", 1000), Ok(Some((900, 999))));
        // 后缀比文件还长 → 整个文件
        assert_eq!(parse_range("bytes=-5000", 1000), Ok(Some((0, 999))));
    }

    #[test]
    fn unsatisfiable() {
        assert_eq!(parse_range("bytes=1000-", 1000), Err(RangeError));
        assert_eq!(parse_range("bytes=1000-1001", 1000), Err(RangeError));
        assert_eq!(parse_range("bytes=-0", 1000), Err(RangeError));
        assert_eq!(parse_range("bytes=0-", 0), Err(RangeError));
    }

    #[test]
    fn ignored_forms() {
        assert_eq!(parse_range("items=0-5", 100), Ok(None));
        assert_eq!(parse_range("bytes=0-1,5-6", 100), Ok(None));
        assert_eq!(parse_range("bytes=-", 100), Ok(None));
        assert_eq!(parse_range("bytes=50-10", 100), Ok(None)); // end < start 视为无效，忽略
        assert_eq!(parse_range("bytes=abc-def", 100), Ok(None));
    }
}
