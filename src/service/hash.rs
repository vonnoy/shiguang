//! 内容哈希工具：统一使用 SHA-256 十六进制字符串。

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

/// 进程内共享的「相对路径 → (文件大小, SHA-256)」缓存：
/// 上传完成时已经算过哈希，扫描器入库时直接取用，避免刚上传的大文件再被完整读一遍。
pub type KnownHashes = Arc<Mutex<HashMap<String, (u64, String)>>>;

pub fn new_known_hashes() -> KnownHashes {
    Arc::new(Mutex::new(HashMap::new()))
}

/// 写入一条已知哈希（超过上限时整表清空，防止异常情况下无限增长）。
pub fn remember_known_hash(cache: &KnownHashes, rel_path: &str, size: u64, hash: &str) {
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    if map.len() > 10_000 {
        map.clear();
    }
    map.insert(rel_path.to_string(), (size, hash.to_string()));
}

/// 取走并消费一条已知哈希；文件大小与记录不一致时丢弃（文件可能已被替换，不能复用旧哈希）。
pub fn take_known_hash(cache: &KnownHashes, rel_path: &str, file_size: u64) -> Option<String> {
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    let (size, hash) = map.remove(rel_path)?;
    (size == file_size).then_some(hash)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

/// 流式计算文件 SHA-256（阻塞，调用方放在 spawn_blocking 里）。
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_known_vector() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
