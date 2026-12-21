//! 视频元数据解析：把 ffprobe JSON 解析为 VideoMeta（含容器 location 标签）。

use serde_json::Value;

use crate::service::metadata::GpsCoord;

#[derive(Debug, Default, Clone)]
pub struct VideoMeta {
    pub duration_ms: Option<i64>,
    /// 显示宽度（已按旋转角校正）
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// 拍摄时间（UTC Unix 秒）
    pub taken_at: Option<i64>,
    /// 视频/音频编码名（ffprobe codec_name，如 hevc / h264 / aac）
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// 容器元数据里的拍摄地点（MOV/MP4 的 location 标签，ISO 6709）
    pub gps: Option<GpsCoord>,
}

/// 解析 `ffprobe -show_format -show_streams -print_format json` 的输出（拆出来方便单测）。
pub fn parse_probe_json(json: &Value) -> VideoMeta {
    // 时长：优先 format.duration，没有再看视频流自己的 duration
    let duration_ms = json
        .pointer("/format/duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|secs| secs.is_finite() && *secs >= 0.0)
        .map(|secs| (secs * 1000.0).round() as i64);
    let mut meta = VideoMeta {
        duration_ms,
        ..Default::default()
    };

    // 拍摄时间：format.tags.creation_time（标签名大小写不敏感）
    meta.taken_at = json
        .get("format")
        .and_then(|f| f.get("tags"))
        .and_then(|tags| tag_ci(tags, "creation_time"))
        .and_then(parse_creation_time);
    // 拍摄地点：iPhone 用 com.apple.quicktime.location.ISO6709，Android 常见 location
    meta.gps = json
        .get("format")
        .and_then(|f| f.get("tags"))
        .and_then(parse_location_tags);

    // 找第一条"真正的"视频流：跳过封面图（attached_pic）
    let video_stream = json
        .get("streams")
        .and_then(|s| s.as_array())
        .and_then(|streams| {
            streams.iter().find(|s| {
                let is_video = s.get("codec_type").and_then(|v| v.as_str()) == Some("video");
                let attached_pic = s
                    .pointer("/disposition/attached_pic")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    == 1;
                is_video && !attached_pic
            })
        });

    if let Some(stream) = video_stream {
        meta.video_codec = stream
            .get("codec_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_ascii_lowercase());
        if meta.duration_ms.is_none() {
            meta.duration_ms = stream
                .get("duration")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|secs| secs.is_finite() && *secs >= 0.0)
                .map(|secs| (secs * 1000.0).round() as i64);
        }
        if meta.taken_at.is_none() {
            meta.taken_at = stream
                .get("tags")
                .and_then(|tags| tag_ci(tags, "creation_time"))
                .and_then(parse_creation_time);
        }

        let width = stream.get("width").and_then(|v| v.as_i64());
        let height = stream.get("height").and_then(|v| v.as_i64());
        let rotation = stream_rotation(stream);

        // 手机竖拍视频：宽高是横的，靠旋转角（±90）校正显示方向
        if rotation.rem_euclid(180) == 90 {
            meta.width = height;
            meta.height = width;
        } else {
            meta.width = width;
            meta.height = height;
        }
    }

    // 第一条音频流的编码（没有音频流 → None）
    meta.audio_codec = json
        .get("streams")
        .and_then(|s| s.as_array())
        .and_then(|streams| {
            streams
                .iter()
                .find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("audio"))
        })
        .and_then(|s| s.get("codec_name").and_then(|v| v.as_str()))
        .map(|s| s.to_ascii_lowercase());

    meta
}

/// 从 format.tags 里按优先级查找并解析位置标签。
fn parse_location_tags(tags: &Value) -> Option<GpsCoord> {
    const KEYS: &[&str] = &["com.apple.quicktime.location.ISO6709", "location", "xyz"];
    KEYS.iter()
        .filter_map(|key| tag_ci(tags, key))
        .find_map(parse_iso6709_location)
}

/// 解析 MOV/MP4 位置标签的 ISO 6709 字符串（十进制度形式），如 `+31.2304+121.4737+/`。
/// 支持正负号、可选海拔、末尾斜杠与 `CRS...` 后缀；解析失败或越界返回 None。
pub fn parse_iso6709_location(raw: &str) -> Option<GpsCoord> {
    let s = raw.trim();
    let s = s.split("CRS").next()?.trim().trim_end_matches('/');
    let bytes = s.as_bytes();
    let mut values = [0.0f64; 2];
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() && count < 2 {
        if bytes[i] == b'+' || bytes[i] == b'-' {
            let start = i;
            i += 1;
            let digits_start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i == digits_start {
                return None;
            }
            values[count] = s[start..i].parse::<f64>().ok()?;
            count += 1;
        } else {
            i += 1;
        }
    }
    if count < 2 {
        return None;
    }
    let (lat, lon) = (values[0], values[1]);
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return None;
    }
    Some(GpsCoord { lat, lon })
}

/// 旋转角可能出现在 stream.side_data_list[].rotation（数字）或 tags.rotate（字符串）。
fn stream_rotation(stream: &Value) -> i64 {
    if let Some(list) = stream.get("side_data_list").and_then(|v| v.as_array()) {
        for item in list {
            if let Some(rot) = item.get("rotation").and_then(|v| v.as_i64()) {
                return rot;
            }
        }
    }
    if let Some(tags) = stream.get("tags")
        && let Some(rot) = tag_ci(tags, "rotate").and_then(|s| s.trim().parse::<i64>().ok())
    {
        return rot;
    }
    0
}

fn tag_ci<'a>(tags: &'a Value, key: &str) -> Option<&'a str> {
    tags.as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, v)| v.as_str())
}

/// 解析 ffprobe 输出的 creation_time。常见格式带时区：`2024-05-01T12:00:00.000000Z`；
/// 也有不带的：`2024-05-01 12:00:00`，按本地时区解释。1970 年之前的视为无效。
pub fn parse_creation_time(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        let ts = dt.timestamp();
        return (ts > 0).then_some(ts);
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, fmt)
            && let Some(dt) = naive.and_local_timezone(chrono::Local).single()
        {
            let ts = dt.timestamp();
            return (ts > 0).then_some(ts);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_creation_time_with_zulu() {
        assert_eq!(
            parse_creation_time("2024-05-01T12:00:00.000000Z"),
            Some(1_714_564_800)
        );
        assert_eq!(
            parse_creation_time("2024-05-01T12:00:00Z"),
            Some(1_714_564_800)
        );
        assert_eq!(
            parse_creation_time("2024-05-01T20:00:00+08:00"),
            Some(1_714_564_800)
        );
    }

    #[test]
    fn rejects_bogus_creation_time() {
        assert_eq!(parse_creation_time(""), None);
        assert_eq!(parse_creation_time("1970-01-01T00:00:00.000000Z"), None);
        assert_eq!(parse_creation_time("0000-00-00 00:00:00"), None);
    }

    #[test]
    fn parses_rotated_phone_video() {
        let json = json!({
            "format": {
                "duration": "12.5",
                "tags": { "creation_time": "2024-05-01T12:00:00.000000Z" }
            },
            "streams": [
                { "codec_type": "audio" },
                {
                    "codec_type": "video",
                    "width": 1920,
                    "height": 1080,
                    "side_data_list": [{ "side_data_type": "Display Matrix", "rotation": -90 }]
                }
            ]
        });
        let meta = parse_probe_json(&json);
        assert_eq!(meta.duration_ms, Some(12_500));
        assert_eq!(meta.taken_at, Some(1_714_564_800));
        // 旋转 90° 后显示为竖屏
        assert_eq!(meta.width, Some(1080));
        assert_eq!(meta.height, Some(1920));
    }

    #[test]
    fn parses_video_and_audio_codec_names() {
        let json = json!({
            "format": { "duration": "3.0" },
            "streams": [
                { "codec_type": "video", "codec_name": "HEVC", "width": 1920, "height": 1080 },
                { "codec_type": "audio", "codec_name": "AAC" }
            ]
        });
        let meta = parse_probe_json(&json);
        assert_eq!(meta.video_codec.as_deref(), Some("hevc"));
        assert_eq!(meta.audio_codec.as_deref(), Some("aac"));
        let json = json!({
            "streams": [{ "codec_type": "video", "codec_name": "h264", "width": 640, "height": 480 }]
        });
        let meta = parse_probe_json(&json);
        assert_eq!(meta.video_codec.as_deref(), Some("h264"));
        assert_eq!(meta.audio_codec, None);
    }

    #[test]
    fn skips_cover_art_stream() {
        let json = json!({
            "format": { "duration": "3.0" },
            "streams": [
                { "codec_type": "video", "width": 600, "height": 600, "disposition": { "attached_pic": 1 } },
                { "codec_type": "video", "width": 1280, "height": 720 }
            ]
        });
        let meta = parse_probe_json(&json);
        assert_eq!(meta.width, Some(1280));
        assert_eq!(meta.height, Some(720));
        assert_eq!(meta.duration_ms, Some(3_000));
        assert_eq!(meta.taken_at, None);
    }

    #[test]
    fn parses_iso6709_location_tags() {
        let p = parse_iso6709_location("+31.2304+121.4737+/").unwrap();
        assert!((p.lat - 31.2304).abs() < 1e-9);
        assert!((p.lon - 121.4737).abs() < 1e-9);
        let p = parse_iso6709_location("-33.8688+151.2093/").unwrap();
        assert!((p.lat + 33.8688).abs() < 1e-9);
        assert!((p.lon - 151.2093).abs() < 1e-9);
        let p = parse_iso6709_location("+31.2304+121.4737+10.5/CRSWGS_84/").unwrap();
        assert!((p.lat - 31.2304).abs() < 1e-9);
        assert!(parse_iso6709_location("").is_none());
        assert!(parse_iso6709_location("+31.2304").is_none());
        assert!(parse_iso6709_location("+91.0+0.0/").is_none());
    }

    #[test]
    fn parses_video_location_from_format_tags() {
        let json = json!({
            "format": {
                "duration": "3.0",
                "tags": {
                    "com.apple.quicktime.location.ISO6709": "+31.2304+121.4737+/",
                    "creation_time": "2024-05-01T12:00:00.000000Z"
                }
            },
            "streams": [{ "codec_type": "video", "codec_name": "h264", "width": 640, "height": 480 }]
        });
        let meta = parse_probe_json(&json);
        let gps = meta.gps.unwrap();
        assert!((gps.lat - 31.2304).abs() < 1e-9);
        assert!((gps.lon - 121.4737).abs() < 1e-9);

        let json = json!({
            "format": { "tags": { "location": "-33.8688+151.2093/" } },
            "streams": [{ "codec_type": "video", "width": 64, "height": 64 }]
        });
        let gps = parse_probe_json(&json).gps.unwrap();
        assert!((gps.lat + 33.8688).abs() < 1e-9);

        let json = json!({
            "format": { "tags": { "location": "not-a-coord" } },
            "streams": []
        });
        assert!(parse_probe_json(&json).gps.is_none());
    }
}
