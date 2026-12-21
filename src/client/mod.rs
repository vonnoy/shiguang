//! 外部资源客户端层：把对第三方进程/工具的调用集中封装成 struct。
//! 业务 Service 只依赖这里的 Client，不直接拼命令行。

pub mod ffmpeg;
