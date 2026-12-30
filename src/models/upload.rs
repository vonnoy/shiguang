//! 多端上传相关结构。

use serde::Serialize;
use ts_rs::TS;

/// 上传成功的一个文件（path 是相对媒体目录的路径，统一 / 分隔）。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UploadedFile {
    pub path: String,
    /// 落盘后的文件名
    pub name: String,
    pub size: u64,
    /// 原始提交的文件名 / 相对路径（用于前端回显）
    pub original: String,
    /// 内容与已有媒体相同（未重复落盘）
    pub duplicate: bool,
    /// 通过哈希预检查直接命中已有文件（秒传，未传输文件内容）
    pub instant: bool,
    /// 对应已有媒体 id（秒传/重复命中时有值）
    pub media_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UploadErrorItem {
    pub original: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UploadResponse {
    pub uploaded: Vec<UploadedFile>,
    pub errors: Vec<UploadErrorItem>,
    /// 其中命中已有内容的文件数
    pub duplicates: usize,
}

/// 秒传预检查响应。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UploadCheckResponse {
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<UploadedFile>,
}

/// 分片上传初始化响应。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ChunkInitResponse {
    pub upload_id: String,
    /// 已接收字节数（断点续传从哪里继续）
    pub offset: u64,
    pub chunk_size: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ChunkProgressResponse {
    pub offset: u64,
}

/// GET /api/upload/session：上传页是否需要口令 / 当前是否已认证。
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UploadSessionStatus {
    pub required: bool,
    pub authenticated: bool,
}
