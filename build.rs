//! 构建期注入版本信息：git 提交短哈希（脏工作区带 `-dirty`）、`git describe` 结果与构建时间。
//!
//! 没有 git（例如从源码压缩包构建）或命令失败时回落 `"unknown"` / `0`，不阻塞构建。
//! 注入的值通过 `env!("SHIGUANG_GIT_SHA")`、`env!("SHIGUANG_GIT_DESCRIBE")`、
//! `env!("SHIGUANG_BUILD_EPOCH")` 在代码里读取（见 `/api/health` 与后台健康概览）。

use std::process::Command;

/// 运行一条 git 子命令，成功且输出非空时返回去掉首尾空白的字符串。
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn main() {
    // 只在 build.rs 或 git HEAD 变化时重新运行（提交 / 切分支会触发重新注入）
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads");

    let sha = git(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_else(|| "unknown".to_string());
    let dirty = git(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    let describe =
        git(&["describe", "--tags", "--always", "--dirty"]).unwrap_or_else(|| sha.clone());
    let build_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    println!(
        "cargo:rustc-env=SHIGUANG_GIT_SHA={sha}{}",
        if dirty { "-dirty" } else { "" }
    );
    println!("cargo:rustc-env=SHIGUANG_GIT_DESCRIBE={describe}");
    println!("cargo:rustc-env=SHIGUANG_BUILD_EPOCH={build_epoch}");
}
