/** 多端上传相关类型
 *
 * 类型定义由 Rust 模型通过 ts-rs 生成到 ./generated/（运行 cargo test 重新生成，勿手改生成文件）。
 */

export type { ChunkInitResponse } from './generated/ChunkInitResponse'
export type { ChunkProgressResponse } from './generated/ChunkProgressResponse'
export type { UploadCheckResponse } from './generated/UploadCheckResponse'
export type { UploadErrorItem } from './generated/UploadErrorItem'
export type { UploadedFile } from './generated/UploadedFile'
export type { UploadResponse } from './generated/UploadResponse'
export type { UploadSessionStatus } from './generated/UploadSessionStatus'
