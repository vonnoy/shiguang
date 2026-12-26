//! bootstrap 模块的单元测试（集中在 tests.rs，业务文件只保留生产代码）。

use super::logging::cleanup_old_logs;

#[test]
fn cleanup_old_logs_removes_only_expired_rotated_files() {
    let dir = tempfile::tempdir().unwrap();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
    for name in [
        "shiguang.2026-11-01",
        "shiguang.2026-11-20",
        "shiguang.2026-12-18",
        "shiguang.2026-12-19",
        "other.2026-11-01",
        "shiguang.keepme",
    ] {
        std::fs::write(dir.path().join(name), b"x").unwrap();
    }
    // 保留 30 天：早于 2026-11-19 的删除
    let removed = cleanup_old_logs(dir.path(), "shiguang", 30, today);
    assert_eq!(removed, 1);
    assert!(!dir.path().join("shiguang.2026-11-01").exists());
    assert!(dir.path().join("shiguang.2026-11-20").exists());
    assert!(dir.path().join("shiguang.2026-12-19").exists());
    assert!(dir.path().join("other.2026-11-01").exists());
    assert!(dir.path().join("shiguang.keepme").exists());
    // 0 = 不清理
    assert_eq!(cleanup_old_logs(dir.path(), "shiguang", 0, today), 0);
    assert!(dir.path().join("shiguang.2026-11-20").exists());
}
