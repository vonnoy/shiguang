//! `.sgbackup` 归档的写入、清单校验、文件名安全校验与解包。

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

use super::{ARCHIVE_EXT, BackupService, Entry, MAGIC, MAX_MANIFEST_BYTES, Manifest};
use crate::error::AppError;
use crate::models::BackupFileInfo;
use crate::service::hash::{hex_encode, sha256_file};

/// 解包恢复时允许的最大总字节数（防止恶意/损坏归档写满磁盘）。
pub(super) const MAX_RESTORE_BYTES: u64 = 64 * 1024 * 1024 * 1024;

impl BackupService {
    pub(super) async fn write_archive(
        &self,
        backups: &Path,
        name: &str,
        snapshot: &Path,
    ) -> Result<BackupFileInfo, AppError> {
        let _timing_step = crate::timing::Step::new("service::backup::archive::write_archive");
        let sources = self.collect_sources(snapshot);
        let created_at = chrono::Utc::now().timestamp();
        let mut entries = Vec::with_capacity(sources.len());
        for (rel, src) in &sources {
            let meta = tokio::fs::metadata(src).await?;
            let hash = tokio::task::spawn_blocking({
                let src = src.clone();
                move || sha256_file(&src)
            })
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("哈希任务异常：{e}")))?
            .map_err(|e| AppError::Internal(anyhow::anyhow!("读取备份文件失败：{e}")))?;
            entries.push(Entry {
                path: rel.clone(),
                size: meta.len(),
                sha256: hash,
            });
        }
        // 记录当前数据库的迁移版本：恢复时若备份来自更新版本的程序，直接拒绝，避免旧程序打开新库
        let schema_version =
            sqlx::query_scalar::<_, Option<i64>>("SELECT MAX(version) FROM _sqlx_migrations")
                .fetch_one(&self.pool)
                .await
                .ok()
                .flatten()
                .unwrap_or(0);
        let manifest = Manifest {
            version: 1,
            created_at,
            files: entries,
            schema_version: Some(schema_version),
        };
        let manifest_json = serde_json::to_vec(&manifest)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("序列化备份清单失败：{e}")))?;
        let final_path = backups.join(name);
        let tmp_path = backups.join(format!(".{name}.tmp"));
        let write_result = tokio::task::spawn_blocking({
            let sources = sources.clone();
            let manifest_json = manifest_json.clone();
            let manifest = manifest.clone();
            let tmp_path = tmp_path.clone();
            let final_path = final_path.clone();
            move || -> anyhow::Result<()> {
                let file = File::create(&tmp_path).context("创建备份文件失败")?;
                let mut out = BufWriter::new(file);
                out.write_all(MAGIC)?;
                out.write_all(&(manifest_json.len() as u32).to_le_bytes())?;
                out.write_all(&manifest_json)?;
                for entry in &manifest.files {
                    let Some((_, src)) = sources.iter().find(|(rel, _)| rel == &entry.path) else {
                        bail!("备份源缺失：{}", entry.path);
                    };
                    let mut input = BufReader::new(File::open(src).context("打开备份源失败")?);
                    let mut buf = vec![0u8; 1024 * 1024];
                    let mut written = 0u64;
                    let mut hasher = Sha256::new();
                    loop {
                        let n = input.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        hasher.update(&buf[..n]);
                        out.write_all(&buf[..n])?;
                        written += n as u64;
                    }
                    // 写入过程中重新计算哈希：若源文件在预计算清单后被修改，这里能立刻发现，
                    // 避免产出一个恢复时必然校验失败的备份。
                    if written != entry.size {
                        bail!("备份写入长度不一致：{}", entry.path);
                    }
                    if hex_encode(&hasher.finalize()) != entry.sha256 {
                        bail!("备份源在写入期间发生变化：{}", entry.path);
                    }
                }
                out.flush()?;
                out.get_ref().sync_all()?;
                drop(out);
                fs::rename(&tmp_path, &final_path).context("保存备份文件失败")?;
                Ok(())
            }
        })
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("写备份任务异常：{e}")))?;
        if let Err(err) = write_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(AppError::Internal(err));
        }
        if !final_path.is_file() {
            return Err(AppError::Internal(anyhow::anyhow!("备份文件未生成")));
        }
        let size = tokio::fs::metadata(&final_path).await?.len();
        Ok(BackupFileInfo {
            name: name.to_string(),
            size,
            created_at,
        })
    }

    /// 需要进入备份的文件：DB 快照、data 根目录文件（如地点映射）、tls/ 与 trash/。
    fn collect_sources(&self, snapshot: &Path) -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> =
            vec![("shiguang.db".to_string(), snapshot.to_path_buf())];
        let data_dir = &self.config.data_dir;
        if let Ok(rd) = fs::read_dir(data_dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if name.starts_with("shiguang.db") || name.starts_with('.') || name == "locked" {
                    continue;
                }
                out.push((name.to_string(), path));
            }
        }
        for sub in ["tls", "trash"] {
            let dir = data_dir.join(sub);
            if dir.is_dir() {
                for entry in walkdir::WalkDir::new(&dir)
                    .follow_links(false)
                    .into_iter()
                    .filter_map(|e| e.ok())
                {
                    if !entry.file_type().is_file() {
                        continue;
                    }
                    if let Ok(rel) = entry.path().strip_prefix(data_dir) {
                        let rel = rel
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/");
                        out.push((rel, entry.into_path()));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

pub(super) fn validate_backup_name(name: &str) -> Result<(), AppError> {
    let safe = !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.starts_with('.')
        && !name.contains("..")
        && name.ends_with(&format!(".{ARCHIVE_EXT}"));
    if safe {
        Ok(())
    } else {
        Err(AppError::BadRequest("备份文件名不合法".to_string()))
    }
}

pub(super) fn unique_backup_name(backups: &Path) -> String {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let mut name = format!("backup-{stamp}.{ARCHIVE_EXT}");
    let mut n = 1;
    while backups.join(&name).exists() {
        name = format!("backup-{stamp}-{n}.{ARCHIVE_EXT}");
        n += 1;
    }
    name
}

pub(super) fn safe_archive_path(rel: &str) -> bool {
    if rel == "shiguang.db" {
        return true;
    }
    if rel.is_empty() || rel.contains('\\') || rel.starts_with('/') || rel.contains(':') {
        return false;
    }
    let segs: Vec<&str> = rel.split('/').collect();
    if segs.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
        return false;
    }
    match segs.as_slice() {
        ["tls", ..] | ["trash", ..] => true,
        [file] => !file.starts_with("shiguang.db") && !file.starts_with('.') && *file != "locked",
        _ => false,
    }
}

fn valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// 解包并校验归档到暂存目录（阻塞）。
pub(super) fn extract_archive(archive: &Path, pending: &Path) -> anyhow::Result<()> {
    if pending.exists() {
        fs::remove_dir_all(pending).context("清理旧的待恢复目录失败")?;
    }
    fs::create_dir_all(pending).context("创建待恢复目录失败")?;
    let mut file = BufReader::new(File::open(archive).context("打开备份文件失败")?);
    let mut magic = [0u8; 6];
    file.read_exact(&mut magic).context("备份文件过短")?;
    if &magic != MAGIC {
        bail!("不是拾光备份文件");
    }
    let mut len_buf = [0u8; 4];
    file.read_exact(&mut len_buf).context("备份头损坏")?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_MANIFEST_BYTES {
        bail!("备份清单长度不合法");
    }
    let mut manifest_buf = vec![0u8; len];
    file.read_exact(&mut manifest_buf)
        .context("读取备份清单失败")?;
    let manifest: Manifest = serde_json::from_slice(&manifest_buf).context("解析备份清单失败")?;
    if manifest.version != 1 {
        bail!("不支持的备份版本：{}", manifest.version);
    }
    let supported = super::latest_migration_version();
    if let Some(schema_version) = manifest.schema_version
        && schema_version > supported
    {
        bail!(
            "备份来自更新版本的拾光（数据库版本 {schema_version}，当前程序最高支持 {supported}），请先升级程序再恢复"
        );
    }
    if !manifest.files.iter().any(|f| f.path == "shiguang.db") {
        bail!("备份里缺少数据库文件");
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut total_bytes: u64 = 0;
    for entry in &manifest.files {
        if !safe_archive_path(&entry.path) {
            bail!("备份包含不安全的路径：{}", entry.path);
        }
        if !seen.insert(entry.path.clone()) {
            bail!("备份清单包含重复路径：{}", entry.path);
        }
        if !valid_sha256_hex(&entry.sha256) {
            bail!("备份清单哈希格式不合法：{}", entry.path);
        }
        total_bytes = total_bytes
            .checked_add(entry.size)
            .filter(|total| *total <= MAX_RESTORE_BYTES)
            .ok_or_else(|| anyhow::anyhow!("备份解压总大小超过上限"))?;
        let out_path = pending.join(&entry.path);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).context("创建恢复子目录失败")?;
        }
        let mut out = BufWriter::new(File::create(&out_path).context("创建恢复文件失败")?);
        let mut hasher = Sha256::new();
        let mut remaining = entry.size;
        let mut buf = vec![0u8; 1024 * 1024];
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            let n = file.read(&mut buf[..want]).context("读取备份内容失败")?;
            if n == 0 {
                bail!("备份文件提前结束：{}", entry.path);
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n]).context("写入恢复文件失败")?;
            remaining -= n as u64;
        }
        out.flush().context("刷新恢复文件失败")?;
        let actual = hex_encode(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(&entry.sha256) {
            bail!("备份文件校验失败：{}", entry.path);
        }
    }
    // SQLite 文件头校验
    let db_head = {
        let mut f = File::open(pending.join("shiguang.db")).context("打开恢复数据库失败")?;
        let mut head = [0u8; 16];
        f.read_exact(&mut head).context("读取恢复数据库头失败")?;
        head
    };
    if &db_head != b"SQLite format 3\0" {
        bail!("备份里的数据库文件无效");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_backup_names_and_paths() {
        assert!(validate_backup_name("backup-20261216-120000.sgbackup").is_ok());
        assert!(validate_backup_name("../evil.sgbackup").is_err());
        assert!(validate_backup_name(".hidden.sgbackup").is_err());
        assert!(safe_archive_path("shiguang.db"));
        assert!(safe_archive_path("tls/cert.pem"));
        assert!(safe_archive_path("trash/1/2.jpg"));
        assert!(safe_archive_path("places.json"));
        assert!(!safe_archive_path("../escape"));
        assert!(!safe_archive_path("proxies/a.jpg"));
        assert!(!safe_archive_path("shiguang.db-wal"));
        assert!(!safe_archive_path("tls/../x"));
    }

    fn write_header_archive(path: &Path, manifest: &Manifest) {
        let json = serde_json::to_vec(manifest).unwrap();
        let mut file = File::create(path).unwrap();
        file.write_all(MAGIC).unwrap();
        file.write_all(&(json.len() as u32).to_le_bytes()).unwrap();
        file.write_all(&json).unwrap();
    }

    #[test]
    fn legacy_manifest_without_schema_version_still_parses() {
        let raw = r#"{"version":1,"created_at":1,"files":[]}"#;
        let manifest: Manifest = serde_json::from_str(raw).unwrap();
        assert_eq!(manifest.schema_version, None);
    }

    #[test]
    fn rejects_backup_from_newer_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("future.sgbackup");
        let manifest = Manifest {
            version: 1,
            created_at: 0,
            files: vec![Entry {
                path: "shiguang.db".into(),
                size: 0,
                sha256: "0".repeat(64),
            }],
            schema_version: Some(super::super::latest_migration_version() + 1),
        };
        write_header_archive(&archive, &manifest);
        let pending = dir.path().join("pending");
        let err = extract_archive(&archive, &pending).unwrap_err();
        assert!(
            format!("{err:#}").contains("更新版本"),
            "unexpected error: {err:#}"
        );
    }
}
