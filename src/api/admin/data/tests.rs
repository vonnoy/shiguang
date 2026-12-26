//! 后台数据接口的单元测试（集中在 tests.rs，业务文件只保留生产代码）。

use super::backups::content_disposition;

#[test]
fn content_disposition_escapes_non_ascii() {
    assert_eq!(
        content_disposition("backup-1.sgbackup"),
        "attachment; filename=\"backup-1.sgbackup\"; filename*=UTF-8''backup-1.sgbackup"
    );
    let s = content_disposition("备份\"x.sgbackup");
    assert!(s.contains("filename=\"___x.sgbackup\""));
    assert!(s.contains("%E5%A4%87"));
    assert!(!s.contains("\"备份"));
}
