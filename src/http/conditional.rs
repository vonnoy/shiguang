//! HTTP 条件请求辅助（ETag 协商），API 媒体流与静态资源共用。

use axum::http::{HeaderMap, header};

/// 判断 If-None-Match 是否命中当前 ETag（支持逗号列表、W/ 弱校验和 *）。
pub fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(raw) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    raw.split(',').any(|part| {
        let tag = part.trim();
        tag == "*" || tag == etag || tag.strip_prefix("W/").map(str::trim) == Some(etag)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn matches_exact_weak_list_and_star() {
        let etag = "\"abc\"";
        assert!(etag_matches(&headers(etag), etag));
        assert!(etag_matches(&headers(&format!("W/{etag}")), etag));
        assert!(etag_matches(&headers(&format!("\"x\", {etag}")), etag));
        assert!(etag_matches(&headers("*"), etag));
        assert!(!etag_matches(&headers("\"other\""), etag));
        assert!(!etag_matches(&HeaderMap::new(), etag));
    }
}
