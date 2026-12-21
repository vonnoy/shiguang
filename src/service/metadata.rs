//! 照片 EXIF 元数据：拍摄时间、方向、显示宽高与 GPS 坐标。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use chrono::{Local, NaiveDateTime};
use exif::{In, Reader, Tag, Value};

/// 拍摄地点的 WGS84 经纬度（EXIF GPS）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpsCoord {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Default, Clone)]
pub struct PhotoMeta {
    /// EXIF 里读到的拍摄时间（UTC Unix 秒）；没有或解析失败为 None，由调用方用 mtime 兜底
    pub taken_at: Option<i64>,
    /// 已按 EXIF 方向校正后的显示宽度（手机竖拍的原图宽高是对调的）
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// EXIF Orientation（1..=8），缺省 1
    pub orientation: u16,
    /// EXIF GPS 坐标；没有 GPS 或全是 0（相机未定位时常写 0,0）为 None
    pub gps: Option<GpsCoord>,
}

/// 读照片元数据。同步函数（磁盘 IO + 解码），调用方应放在 `spawn_blocking` 里跑。
///
/// 注意：EXIF 的 DateTimeOriginal 是不带时区的"相机本地时间"（如 2021:07:15 09:30:00），
/// 这里按服务器本地时区解释。家用场景服务器和相机在同一时区时是正确的。
pub fn read_photo_meta(path: &Path) -> PhotoMeta {
    let mut meta = PhotoMeta {
        orientation: 1,
        ..Default::default()
    };

    let exif = File::open(path).ok().and_then(|file| {
        let mut reader = BufReader::new(file);
        // 不是 JPEG/支持 EXIF 的格式、或文件损坏 → None
        Reader::new().read_from_container(&mut reader).ok()
    });

    if let Some(exif) = exif {
        // 优先"拍摄时间"，其次"数字化时间"，最后"文件修改时间"标签
        meta.taken_at = ascii_field(&exif, Tag::DateTimeOriginal)
            .or_else(|| ascii_field(&exif, Tag::DateTimeDigitized))
            .or_else(|| ascii_field(&exif, Tag::DateTime))
            .and_then(|s| parse_exif_datetime(&s));

        meta.orientation = exif
            .get_field(Tag::Orientation, In::PRIMARY)
            .and_then(|field| match &field.value {
                Value::Short(values) => values.first().copied(),
                _ => None,
            })
            .filter(|o| (1..=8).contains(o))
            .unwrap_or(1);

        meta.gps = gps_from_exif(&exif);
    }

    if let Ok((w, h)) = image::image_dimensions(path) {
        let (w, h) = (w as i64, h as i64);
        // EXIF 方向 5..=8 表示要旋转 90°/270°，显示宽高对调
        if matches!(meta.orientation, 5..=8) {
            meta.width = Some(h);
            meta.height = Some(w);
        } else {
            meta.width = Some(w);
            meta.height = Some(h);
        }
    }

    meta
}

/// 只读 EXIF GPS（自动打标补读老照片用，不解码图像）。
/// 文件打不开 / 没有 EXIF / 没有 GPS 都返回 None。
pub fn read_gps(path: &Path) -> Option<GpsCoord> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let exif = Reader::new().read_from_container(&mut reader).ok()?;
    gps_from_exif(&exif)
}

/// 从 EXIF 里拼出经纬度：GPSLatitude/GPSLongitude 是 [度, 分, 秒] 三个 RATIONAL，
/// GPSLatitudeRef/GPSLongitudeRef 是 "N"/"S"、"E"/"W"（缺省按 N/E）。
fn gps_from_exif(exif: &exif::Exif) -> Option<GpsCoord> {
    let lat_raw = dms_to_degrees(&exif.get_field(Tag::GPSLatitude, In::PRIMARY)?.value)?;
    let lon_raw = dms_to_degrees(&exif.get_field(Tag::GPSLongitude, In::PRIMARY)?.value)?;
    let lat_ref = ascii_field(exif, Tag::GPSLatitudeRef).unwrap_or_else(|| "N".to_string());
    let lon_ref = ascii_field(exif, Tag::GPSLongitudeRef).unwrap_or_else(|| "E".to_string());

    let lat = match lat_ref.chars().next()?.to_ascii_uppercase() {
        'S' => -lat_raw,
        'N' => lat_raw,
        _ => return None,
    };
    let lon = match lon_ref.chars().next()?.to_ascii_uppercase() {
        'W' => -lon_raw,
        'E' => lon_raw,
        _ => return None,
    };

    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return None;
    }
    // 0,0 通常是相机没拿到定位时写的占位值
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    Some(GpsCoord { lat, lon })
}

/// [度, 分, 秒] 三个有理数 → 十进制度（不带正负号）。分母为 0 / 数量不对返回 None。
fn dms_to_degrees(value: &Value) -> Option<f64> {
    let Value::Rational(parts) = value else {
        return None;
    };
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|r| r.denom == 0) {
        return None;
    }
    let mut deg = 0.0;
    for (i, r) in parts.iter().enumerate() {
        deg += r.to_f64() / 60f64.powi(i as i32);
    }
    Some(deg)
}

fn ascii_field(exif: &exif::Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Ascii(chunks) = &field.value else {
        return None;
    };
    let bytes = chunks.first()?;
    let s = String::from_utf8_lossy(bytes)
        .trim_matches('\0')
        .trim()
        .to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// 解析 EXIF 时间字符串 "YYYY:MM:DD HH:MM:SS"（相机本地时间 → UTC Unix 秒）。
/// "0000:00:00 00:00:00" 之类无效值解析失败返回 None。
pub fn parse_exif_datetime(s: &str) -> Option<i64> {
    let naive = NaiveDateTime::parse_from_str(s.trim(), "%Y:%m:%d %H:%M:%S").ok()?;
    let dt = naive.and_local_timezone(Local).single()?;
    Some(dt.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exif_datetime_as_local_time() {
        let expected = chrono::NaiveDate::from_ymd_opt(2021, 7, 15)
            .unwrap()
            .and_hms_opt(9, 30, 0)
            .unwrap()
            .and_local_timezone(Local)
            .single()
            .unwrap()
            .timestamp();
        assert_eq!(parse_exif_datetime("2021:07:15 09:30:00"), Some(expected));
    }

    #[test]
    fn rejects_invalid_exif_datetime() {
        assert_eq!(parse_exif_datetime("0000:00:00 00:00:00"), None);
        assert_eq!(parse_exif_datetime(""), None);
        assert_eq!(parse_exif_datetime("not a date"), None);
    }

    #[test]
    fn converts_dms_rationals_to_decimal_degrees() {
        let v = Value::Rational(vec![
            exif::Rational { num: 31, denom: 1 },
            exif::Rational { num: 13, denom: 1 },
            exif::Rational { num: 48, denom: 1 },
        ]);
        let deg = dms_to_degrees(&v).unwrap();
        assert!((deg - (31.0 + 13.0 / 60.0 + 48.0 / 3600.0)).abs() < 1e-9);

        // 带小数的秒（常见于手机 GPS）
        let v = Value::Rational(vec![
            exif::Rational { num: 121, denom: 1 },
            exif::Rational { num: 28, denom: 1 },
            exif::Rational {
                num: 1250,
                denom: 100,
            },
        ]);
        let deg = dms_to_degrees(&v).unwrap();
        assert!((deg - (121.0 + 28.0 / 60.0 + 12.5 / 3600.0)).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_dms_values() {
        assert_eq!(dms_to_degrees(&Value::Ascii(vec![b"N".to_vec()])), None);
        assert_eq!(dms_to_degrees(&Value::Rational(vec![])), None);
        assert_eq!(
            dms_to_degrees(&Value::Rational(vec![exif::Rational { num: 1, denom: 0 }])),
            None
        );
    }
}
