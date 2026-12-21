//! 相似照片检测：dHash 感知哈希 + 汉明距离聚类。
//! 两两比较放到 spawn_blocking，并用高 16 位分桶预过滤（总距离 ≤ d 必然高 16 位距离 ≤ d），
//! 避免大库下把异步运行时线程长时间卡住。

use std::collections::HashMap;
use std::path::Path;

use crate::error::AppError;
use crate::models::{MediaItem, SimilarGroup};
use crate::repository::media::MediaRepository;

/// 计算图片文件的 dHash（9×8 灰度相邻像素比较，输出 16 位十六进制）。
pub fn dhash_file(path: &Path) -> Option<String> {
    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = img.to_luma8();
    let small = image::imageops::resize(&small, 9, 8, image::imageops::FilterType::Triangle);
    let mut bits: u64 = 0;
    let mut bit = 0;
    for y in 0..8 {
        for x in 0..8 {
            let a = small.get_pixel(x, y)[0];
            let b = small.get_pixel(x + 1, y)[0];
            if a > b {
                bits |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    Some(format!("{bits:016x}"))
}

/// 两个十六进制感知哈希的汉明距离；解析失败返回 None。
pub fn hamming(a: &str, b: &str) -> Option<u32> {
    let x = u64::from_str_radix(a, 16).ok()?;
    let y = u64::from_str_radix(b, 16).ok()?;
    Some((x ^ y).count_ones())
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// 纯计算：给定 (行下标, 哈希值)，返回并查集 parent 数组（长度为 row_count）。
/// 距离 ≤ max_distance 的条目合并。距离 <= 8 时用高 16 位分桶剪枝，否则直接两两比较。
pub fn cluster_parents(row_count: usize, parsed: &[(usize, u64)], max_distance: u32) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..row_count).collect();
    if parsed.len() < 2 {
        return parent;
    }
    let union = |a: usize, b: usize, parent: &mut Vec<usize>| {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    };
    if max_distance <= 8 {
        // 所有与给定高 16 位异或后 popcount <= d 的掩码
        let deltas: Vec<u16> = (0..=u16::MAX)
            .filter(|m| m.count_ones() <= max_distance)
            .collect();
        let mut buckets: HashMap<u16, Vec<usize>> = HashMap::new();
        for (k, &(_, h)) in parsed.iter().enumerate() {
            buckets.entry((h >> 48) as u16).or_default().push(k);
        }
        for (k, &(idx_k, h_k)) in parsed.iter().enumerate() {
            let high = (h_k >> 48) as u16;
            for &delta in &deltas {
                if let Some(list) = buckets.get(&(high ^ delta)) {
                    for &j in list {
                        if j <= k {
                            continue;
                        }
                        let (idx_j, h_j) = parsed[j];
                        if (h_k ^ h_j).count_ones() <= max_distance {
                            union(idx_k, idx_j, &mut parent);
                        }
                    }
                }
            }
        }
    } else {
        for i in 0..parsed.len() {
            for j in (i + 1)..parsed.len() {
                if (parsed[i].1 ^ parsed[j].1).count_ones() <= max_distance {
                    union(parsed[i].0, parsed[j].0, &mut parent);
                }
            }
        }
    }
    parent
}

/// 相似照片服务。
pub struct SimilarService {
    media_repo: MediaRepository,
}

impl SimilarService {
    pub fn new(media_repo: MediaRepository) -> Self {
        Self { media_repo }
    }

    /// 按感知哈希汉明距离分组：距离 ≤ max_distance 的照片归为一组，只返回至少两张的组。
    pub async fn groups(&self, max_distance: u32) -> Result<Vec<SimilarGroup>, AppError> {
        let _timing_step = crate::timing::Step::new("service::similar::groups");
        let rows = self.media_repo.list_photo_hashes().await?;
        let row_count = rows.len();
        let parsed: Vec<(usize, u64)> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                r.perceptual_hash
                    .as_deref()
                    .and_then(|h| u64::from_str_radix(h, 16).ok())
                    .map(|v| (i, v))
            })
            .collect();
        let mut parent =
            tokio::task::spawn_blocking(move || cluster_parents(row_count, &parsed, max_distance))
                .await
                .map_err(|e| AppError::Internal(anyhow::anyhow!("相似照片计算任务异常：{e}")))?;

        let mut buckets: HashMap<usize, Vec<crate::models::MediaRow>> = HashMap::new();
        for (i, row) in rows.into_iter().enumerate() {
            let root = find(&mut parent, i);
            buckets.entry(root).or_default().push(row);
        }
        let mut groups: Vec<SimilarGroup> = buckets
            .into_values()
            .filter(|items| items.len() > 1)
            .map(|items| {
                let hash = items
                    .first()
                    .and_then(|r| r.perceptual_hash.clone())
                    .unwrap_or_default();
                let count = items.len();
                SimilarGroup {
                    hash,
                    count,
                    items: items.into_iter().map(MediaItem::from).collect(),
                }
            })
            .collect();
        groups.sort_by(|a, b| b.count.cmp(&a.count).then(a.hash.cmp(&b.hash)));
        Ok(groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hamming_counts_different_bits() {
        assert_eq!(hamming("0000000000000000", "0000000000000000"), Some(0));
        assert_eq!(hamming("0000000000000000", "000000000000000f"), Some(4));
        assert_eq!(hamming("zz", "00"), None);
    }

    #[test]
    fn dhash_is_stable_for_same_image() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.jpg");
        let img = image::RgbImage::from_fn(64, 48, |x, y| {
            image::Rgb([(x * 4) as u8, (y * 5) as u8, 80])
        });
        img.save(&path).unwrap();
        let h1 = dhash_file(&path).unwrap();
        let h2 = dhash_file(&path).unwrap();
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 16);
    }

    #[test]
    fn bucket_prefilter_matches_bruteforce() {
        // 含不同高位的相近哈希、以及跨桶边界的近邻
        let parsed: Vec<(usize, u64)> = vec![
            (0, 0x0000_0000_0000_0000),
            (1, 0x0000_0000_0000_0003), // 与 0 距离 2
            (2, 0x0001_0000_0000_0000), // 高 16 位差 1，与 0 距离 1
            (3, 0xFFFF_FFFF_FFFF_FFFF), // 远离其它
            (4, 0x0001_0000_0000_0001), // 与 1 高 16 位差 1，总距离 3
            (5, 0xAAAA_0000_0000_0000),
            (6, 0xAAAB_0000_0000_0000), // 与 5 距离 1
        ];
        let mut fast = cluster_parents(7, &parsed, 2);
        // 测试内用连通分量 BFS 暴力计算 d=2 的期望分组
        let d = 2u32;
        let mut visited = [false; 7];
        let mut g2: Vec<Vec<usize>> = Vec::new();
        for s in 0..7 {
            if visited[s] {
                continue;
            }
            visited[s] = true;
            let mut stack = vec![s];
            let mut comp = Vec::new();
            while let Some(x) = stack.pop() {
                comp.push(x);
                for y in 0..7 {
                    if !visited[y] && (parsed[x].1 ^ parsed[y].1).count_ones() <= d {
                        visited[y] = true;
                        stack.push(y);
                    }
                }
            }
            if comp.len() > 1 {
                comp.sort_unstable();
                g2.push(comp);
            }
        }
        g2.sort();
        let mut map1: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..7 {
            map1.entry(find(&mut fast, i)).or_default().push(i);
        }
        let mut g1: Vec<Vec<usize>> = map1.into_values().filter(|g| g.len() > 1).collect();
        for g in g1.iter_mut() {
            g.sort_unstable();
        }
        g1.sort();
        assert_eq!(g1, g2);
        assert_eq!(g1, vec![vec![0, 1, 2, 4], vec![5, 6]]);
    }
}
