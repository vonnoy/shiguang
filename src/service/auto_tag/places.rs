//! places.json 读写、校验，以及距离计算 / 事件标签命名等纯函数。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::models::Place;
use crate::service::collection::{MAX_TAG_VALUE_CHARS, normalize_tag_value};

/// 地点映射表文件名（放在数据目录，即 SHIGUANG_DATA_DIR 下）
pub const PLACES_FILE_NAME: &str = "places.json";

#[derive(Debug, serde::Deserialize)]
struct PlacesFile {
    #[serde(default)]
    places: Vec<Place>,
}

pub fn places_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PLACES_FILE_NAME)
}

/// Windows 下规范化后的路径带 `\\?\` 前缀，展示给整理者时去掉。
pub(crate) fn display_path(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

fn fingerprint(bytes: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    bytes.len().hash(&mut h);
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// 读取并校验地点映射表。文件不存在不算错（返回空列表 + "missing" 指纹）；
/// JSON 坏 / 字段不合法返回错误（后台会在任务状态里显示原因）。
pub fn load_places(data_dir: &Path) -> anyhow::Result<(Vec<Place>, String)> {
    let path = places_path(data_dir);
    let raw = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((Vec::new(), "missing".to_string()));
        }
        Err(e) => {
            return Err(anyhow::anyhow!(
                "读取地点映射表失败（{}）：{e}",
                display_path(&path)
            ));
        }
    };
    let fp = fingerprint(&raw);
    let parsed: PlacesFile = serde_json::from_slice(&raw)
        .map_err(|e| anyhow::anyhow!("地点映射表 JSON 格式不对（{}）：{e}", display_path(&path)))?;
    let places = validate_places(parsed.places)?;
    Ok((places, fp))
}

/// 校验并规整地点列表（文件读取和后台保存共用）。
pub fn validate_places(raw: Vec<Place>) -> anyhow::Result<Vec<Place>> {
    let mut places = Vec::with_capacity(raw.len());
    for (i, p) in raw.into_iter().enumerate() {
        let n = i + 1;
        let name = normalize_tag_value(&p.name)
            .map_err(|e| anyhow::anyhow!("地点 #{n} 的 name 不合法：{e}"))?;
        if !p.lat.is_finite() || !(-90.0..=90.0).contains(&p.lat) {
            return Err(anyhow::anyhow!(
                "地点 #{n}（{name}）的 lat 必须在 -90 ~ 90 之间"
            ));
        }
        if !p.lon.is_finite() || !(-180.0..=180.0).contains(&p.lon) {
            return Err(anyhow::anyhow!(
                "地点 #{n}（{name}）的 lon 必须在 -180 ~ 180 之间"
            ));
        }
        if !p.radius_m.is_finite() || p.radius_m <= 0.0 {
            return Err(anyhow::anyhow!("地点 #{n}（{name}）的 radius_m 必须大于 0"));
        }
        places.push(Place {
            name,
            lat: p.lat,
            lon: p.lon,
            radius_m: p.radius_m,
        });
    }
    Ok(places)
}

/// 整表保存 places.json（校验 → 临时文件 → 原子 rename）。
pub fn save_places(data_dir: &Path, raw: Vec<Place>) -> anyhow::Result<Vec<Place>> {
    let places = validate_places(raw)?;
    let path = places_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| anyhow::anyhow!("创建数据目录失败（{}）：{e}", display_path(parent)))?;
    }
    let doc = serde_json::json!({ "places": &places });
    let text = serde_json::to_string_pretty(&doc)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| anyhow::anyhow!("写入地点映射表失败（{}）：{e}", display_path(&tmp)))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| anyhow::anyhow!("保存地点映射表失败（{}）：{e}", display_path(&path)))?;
    Ok(places)
}

/// 两点球面距离（米），Haversine。
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let to_rad = |d: f64| d.to_radians();
    let dlat = to_rad(lat2 - lat1);
    let dlon = to_rad(lon2 - lon1);
    let a = (dlat / 2.0).sin().powi(2)
        + to_rad(lat1).cos() * to_rad(lat2).cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().asin()
}

/// 在映射表里找离 (lat, lon) 最近、且距离不超过各自半径的地点。
pub fn nearest_place(places: &[Place], lat: f64, lon: f64) -> Option<&Place> {
    let mut best: Option<(&Place, f64)> = None;
    for p in places {
        let d = haversine_m(lat, lon, p.lat, p.lon);
        if d <= p.radius_m && best.is_none_or(|(_, best_d)| d < best_d) {
            best = Some((p, d));
        }
    }
    best.map(|(p, _)| p)
}

/// 事件标签名：`{地点} · {年}年{月}月{日}日`。地点太长时截断，保证总长不超过标签上限。
pub fn event_label(location: &str, year: i64, md: &str) -> Option<String> {
    let (m, d) = md.split_once('-')?;
    let m: u32 = m.parse().ok()?;
    let d: u32 = d.parse().ok()?;
    let suffix = format!(" · {year}年{m}月{d}日");
    let avail = MAX_TAG_VALUE_CHARS.saturating_sub(suffix.chars().count());
    if avail == 0 {
        return None;
    }
    let loc: String = location.chars().take(avail).collect();
    Some(format!("{loc}{suffix}"))
}
