//! 拾光（shiguang）程序入口。
//!
//! 启动 / 运行 / 退出流程在 [`shiguang::bootstrap`]；这里只保留二进制入口。

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    shiguang::bootstrap::run().await
}
