//! 回收站服务的单元测试（集中在 tests.rs，业务文件只保留生产代码）。

use super::trash_days_left;

#[test]
fn days_left_rounds_up_and_clamps() {
    assert_eq!(trash_days_left(1000, 30, 1000), 30);
    assert_eq!(trash_days_left(1000, 30, 1000 + 29 * 86400), 1);
    assert_eq!(trash_days_left(1000, 30, 1000 + 30 * 86400), 0);
    assert_eq!(trash_days_left(1000, 30, 1000 + 40 * 86400), 0);
}
