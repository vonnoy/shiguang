//! 帖子纯逻辑单测（排序时、摘要、游标、内容校验）。

use super::admin::normalize_content;
use super::*;

#[test]
fn featured_post_resurfaces_every_period() {
    const DAY: i64 = 24 * 3600;
    let p = 1_000_000i64;
    // 普通帖永远按发布时间
    assert_eq!(effective_sort_ts(p, false, p + 30 * DAY), p);
    // 精选帖：发布当下 = 发布时间
    assert_eq!(effective_sort_ts(p, true, p), p);
    // 不到一个周期不动
    assert_eq!(effective_sort_ts(p, true, p + FEATURED_PERIOD_SECS - 1), p);
    // 满 3 天刷新到当前刻度
    assert_eq!(
        effective_sort_ts(p, true, p + FEATURED_PERIOD_SECS),
        p + FEATURED_PERIOD_SECS
    );
    assert_eq!(
        effective_sort_ts(p, true, p + FEATURED_PERIOD_SECS + 5 * 3600),
        p + FEATURED_PERIOD_SECS
    );
    // 两周后仍在最近一次刷新点（最多落后一个周期，不会沉底）
    assert_eq!(
        effective_sort_ts(p, true, p + 14 * DAY + 1234),
        p + 12 * DAY
    );
    // 发布时间在未来（时钟偏差）时不倒退
    assert_eq!(effective_sort_ts(p, true, p - 100), p);
}

#[test]
fn excerpt_collapses_whitespace_and_truncates() {
    assert_eq!(excerpt_of("  第一行\n\n第二行  "), "第一行 第二行");
    let long = "字".repeat(120);
    let ex = excerpt_of(&long);
    assert_eq!(ex.chars().count(), EXCERPT_CHARS + 1);
    assert!(ex.ends_with('…'));
    let exact = "字".repeat(EXCERPT_CHARS);
    assert_eq!(excerpt_of(&exact), exact);
}

#[test]
fn feed_cursor_roundtrip_and_rejects_garbage() {
    let c = encode_feed_cursor('p', 123, 45);
    assert_eq!(c, "p:123:45");
    assert_eq!(decode_feed_cursor(&c).unwrap(), Some(('p', 123, 45)));
    assert_eq!(decode_feed_cursor("m:-5:7").unwrap(), Some(('m', -5, 7)));
    assert_eq!(decode_feed_cursor("").unwrap(), None);
    assert!(decode_feed_cursor("x:1:2").is_err());
    assert!(decode_feed_cursor("m:1").is_err());
    assert!(decode_feed_cursor("m:a:2").is_err());
    assert!(decode_feed_cursor("m:1:2:3").is_err());
}

#[test]
fn title_and_body_normalization() {
    assert_eq!(
        normalize_content("  周末的客厅  ", "  正文 \n").unwrap(),
        ("周末的客厅".to_string(), "  正文".to_string())
    );
    assert!(normalize_content(&"标".repeat(MAX_TITLE_CHARS + 1), "").is_err());
    assert!(normalize_content("ok", &"字".repeat(MAX_BODY_CHARS + 1)).is_err());
    assert!(normalize_content("", "").is_ok(), "草稿允许没标题");
}
