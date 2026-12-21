//! 自动打标相关纯逻辑单测。

use super::*;
use crate::models::Place;
use crate::repository::auto_tag::GpsPoint;
use crate::service::collection::MAX_TAG_VALUE_CHARS;

fn place(name: &str, lat: f64, lon: f64, radius_m: f64) -> Place {
    Place {
        name: name.to_string(),
        lat,
        lon,
        radius_m,
    }
}

#[test]
fn haversine_known_distances() {
    // 纬度 1 度约 111.19 km
    let d = haversine_m(0.0, 0.0, 1.0, 0.0);
    assert!((d - 111_195.0).abs() < 200.0, "d={d}");
    // 同一点距离为 0
    assert_eq!(haversine_m(31.23, 121.47, 31.23, 121.47), 0.0);
}

#[test]
fn nearest_place_respects_radius_and_picks_closest() {
    let places = vec![
        place("家", 31.2304, 121.4737, 200.0),
        place("公司", 31.2400, 121.4800, 300.0),
    ];
    // 离家约 30 米
    let p = nearest_place(&places, 31.2307, 121.4737).unwrap();
    assert_eq!(p.name, "家");
    // 半径外
    assert!(nearest_place(&places, 31.2500, 121.4737).is_none());
    // 两个都在半径内时取更近的
    let places2 = vec![
        place("远", 31.2304, 121.4737, 5000.0),
        place("近", 31.2305, 121.4737, 5000.0),
    ];
    assert_eq!(
        nearest_place(&places2, 31.23049, 121.4737).unwrap().name,
        "近"
    );
}

#[test]
fn event_labels_format_and_truncate() {
    assert_eq!(
        event_label("客厅", 2025, "03-15").as_deref(),
        Some("客厅 · 2025年3月15日")
    );
    assert_eq!(event_label("客厅", 2025, "bad"), None);
    let long = "很".repeat(40);
    let label = event_label(&long, 2025, "12-31").unwrap();
    assert!(label.chars().count() <= MAX_TAG_VALUE_CHARS);
    assert!(label.ends_with(" · 2025年12月31日"));
}

#[test]
fn cluster_points_groups_nearby_photos() {
    let p = |id: i64, lat: f64, lon: f64| GpsPoint {
        id,
        lat,
        lon,
        taken_at: id * 100,
    };
    let pts = vec![
        p(1, 31.2304, 121.4737),
        p(2, 31.2307, 121.4737),
        p(3, 31.2305, 121.4740),
        p(4, 31.2304, 121.4760), // ~215m 外：不并进来
        p(5, 31.2400, 121.4737),
        p(6, 31.2402, 121.4737), // 只有 2 张不成候选
    ];
    let c = cluster_points(&pts);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].count, 3);
    assert_eq!(c[0].radius_m, 150.0, "小簇建议半径下限 150 米");
    assert_eq!(
        c[0].sample_media_ids,
        vec![3, 2, 1],
        "代表照片按拍摄时间新的在前"
    );
    // 少一张就不成候选
    assert!(cluster_points(&pts[..2]).is_empty());
}

#[test]
fn places_file_parses_and_validates() {
    let dir = tempfile::tempdir().unwrap();
    // 文件不存在 → 空列表，不是错误
    let (places, fp) = load_places(dir.path()).unwrap();
    assert!(places.is_empty());
    assert_eq!(fp, "missing");

    std::fs::write(
            places_path(dir.path()),
            r#"{"places":[{"name":" 家 ","lat":31.2304,"lon":121.4737},{"name":"公园","lat":31.1,"lon":121.4,"radius_m":500}]}"#,
        )
        .unwrap();
    let (places, fp1) = load_places(dir.path()).unwrap();
    assert_eq!(places.len(), 2);
    assert_eq!(places[0].name, "家");
    assert_eq!(places[0].radius_m, 200.0, "radius_m 缺省 200 米");
    assert_eq!(places[1].radius_m, 500.0);
    assert_ne!(fp1, "missing");

    // 内容变了指纹跟着变（触发重新打标）
    std::fs::write(places_path(dir.path()), r#"{"places":[]}"#).unwrap();
    let (places, fp2) = load_places(dir.path()).unwrap();
    assert!(places.is_empty());
    assert_ne!(fp1, fp2);

    // 非法经纬度 / 半径 / JSON → 报错
    std::fs::write(
        places_path(dir.path()),
        r#"{"places":[{"name":"坏","lat":123,"lon":0}]}"#,
    )
    .unwrap();
    assert!(load_places(dir.path()).is_err());
    std::fs::write(
        places_path(dir.path()),
        r#"{"places":[{"name":"坏","lat":0,"lon":0,"radius_m":0}]}"#,
    )
    .unwrap();
    assert!(load_places(dir.path()).is_err());
    std::fs::write(places_path(dir.path()), "not json").unwrap();
    assert!(load_places(dir.path()).is_err());
}
