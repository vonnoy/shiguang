/** 多端上传相关类型 */

export interface UploadedFile {
  path: string
  name: string
  size: number
  original: string
  /** 内容与已有媒体相同 */
  duplicate: boolean
  /** 哈希预检查命中（秒传，未传输文件内容） */
  instant: boolean
  media_id: number | null
}

export interface UploadErrorItem {
  original: string
  error: string
}

export interface UploadResponse {
  uploaded: UploadedFile[]
  errors: UploadErrorItem[]
  duplicates: number
}

export interface UploadCheckResponse {
  exists: boolean
  file?: UploadedFile
}

export interface UploadSessionStatus {
  required: boolean
  authenticated: boolean
}

export interface ChunkInitResponse {
  upload_id: string
  offset: number
  chunk_size: number
}

export interface ChunkProgressResponse {
  offset: number
}
