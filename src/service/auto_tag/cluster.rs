//! 候选地点聚类：空间网格近似 + 并查集。

use std::collections::HashMap;

use crate::models::PlaceCandidate;
use crate::repository::auto_tag::GpsPoint;

use super::haversine_m;

// ---------- 候选地点聚类（从照片 GPS 自动找常去地点） ----------

/// 两点距离 ≤ 这个值（米）就归进同一簇
const CANDIDATE_LINK_M: f64 = 120.0;
/// 至少几张照片才算一个候选地点
const CANDIDATE_MIN_PHOTOS: usize = 3;

#[derive(Debug, Clone)]
struct ClusterPoint {
    id: i64,
    lat: f64,
    lon: f64,
    taken_at: i64,
}

fn find_root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find_root(parent, a);
    let rb = find_root(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

/// 纯聚类逻辑（可单测）：空间网格近似 + 并查集，120m 内相连的 GPS 点成簇，≥3 张才输出。
/// 输出按张数倒序；lat/lon 是质心，radius_m 取簇内最远距离×1.3（150~500 米）。
pub fn cluster_points(points: &[GpsPoint]) -> Vec<PlaceCandidate> {
    fn cluster_samples(samples: &[ClusterPoint]) -> Vec<PlaceCandidate> {
        if samples.is_empty() {
            return Vec::new();
        }
        const CELL_DEG: f64 = 0.002; // ≈ 220m
        let cell_of = |lat: f64, lon: f64| -> (i64, i64) {
            (
                (lat / CELL_DEG).floor() as i64,
                (lon / CELL_DEG).floor() as i64,
            )
        };
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let mut parent: Vec<usize> = (0..samples.len()).collect();
        for (i, p) in samples.iter().enumerate() {
            let (cx, cy) = cell_of(p.lat, p.lon);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(list) = grid.get(&(cx + dx, cy + dy)) {
                        for &j in list {
                            if haversine_m(p.lat, p.lon, samples[j].lat, samples[j].lon)
                                <= CANDIDATE_LINK_M
                            {
                                union(&mut parent, i, j);
                            }
                        }
                    }
                }
            }
            grid.entry((cx, cy)).or_default().push(i);
        }
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..samples.len() {
            let r = find_root(&mut parent, i);
            groups.entry(r).or_default().push(i);
        }
        let mut out = Vec::new();
        for mut idxs in groups.into_values() {
            if idxs.len() < CANDIDATE_MIN_PHOTOS {
                continue;
            }
            let n = idxs.len() as f64;
            let lat = idxs.iter().map(|&i| samples[i].lat).sum::<f64>() / n;
            let lon = idxs.iter().map(|&i| samples[i].lon).sum::<f64>() / n;
            let max_d = idxs
                .iter()
                .map(|&i| haversine_m(lat, lon, samples[i].lat, samples[i].lon))
                .fold(0.0_f64, f64::max);
            let radius_m = (max_d * 1.3).clamp(150.0, 500.0).round();
            let first_taken_at = idxs.iter().map(|&i| samples[i].taken_at).min().unwrap_or(0);
            let last_taken_at = idxs.iter().map(|&i| samples[i].taken_at).max().unwrap_or(0);
            idxs.sort_by(|&a, &b| samples[b].taken_at.cmp(&samples[a].taken_at));
            let sample_media_ids = idxs.iter().take(3).map(|&i| samples[i].id).collect();
            out.push(PlaceCandidate {
                key: format!("{lat:.5},{lon:.5}"),
                lat,
                lon,
                radius_m,
                count: idxs.len(),
                first_taken_at,
                last_taken_at,
                sample_media_ids,
                existing_place: None,
            });
        }
        out.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last_taken_at.cmp(&a.last_taken_at))
        });
        out
    }
    let samples: Vec<ClusterPoint> = points
        .iter()
        .map(|p| ClusterPoint {
            id: p.id,
            lat: p.lat,
            lon: p.lon,
            taken_at: p.taken_at,
        })
        .collect();
    cluster_samples(&samples)
}
