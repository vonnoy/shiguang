/**
 * 上传页纯逻辑：文件校验、重试/分片续传、预览 URL 创建。
 * 与 React 无关，方便单测（vitest 环境无 IndexedDB 时不会加载 IndexedDB）。
 */

import type { UploadResponse } from '../../api/types'
import { UploadError, uploadApi } from '../../api/upload'

export const MEDIA_EXT_RE =
  /\.(jpe?g|png|gif|webp|bmp|tiff?|heic|heif|mp4|mov|m4v|webm|mkv|avi|3gp)$/i
export const IMAGE_EXT_RE = /\.(jpe?g|png|gif|webp|bmp|tiff?|heic|heif)$/i
export const UPLOAD_CONCURRENCY = 2
/** 超过此大小的文件走分片上传（可断点续传、失败自动重试） */
export const CHUNK_THRESHOLD = 4 * 1024 * 1024
/** 秒传预检查最大文件大小（超过则跳过预检查，直接上传由服务端哈希判重） */
export const MAX_HASH_BYTES = 128 * 1024 * 1024
/** 预览图最大文件大小 */
const PREVIEW_MAX_BYTES = 80 * 1024 * 1024

export type ItemStatus = 'pending' | 'uploading' | 'done' | 'error'

export interface UploadItem {
  id: string
  file: File
  relPath?: string
  previewUrl?: string
  status: ItemStatus
  progress: number
  error?: string
  serverPath?: string
  /** 内容与已有媒体相同（未重复落盘） */
  duplicate?: boolean
  /** 哈希预检查命中（秒传，未传输文件内容） */
  instant?: boolean
}

export interface UploadSummary {
  ok: number
  failed: number
  added: number
  scanFailed: number
  duplicates: number
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`
}

export function newId(): string {
  try {
    return crypto.randomUUID()
  } catch {
    return `${Date.now()}-${Math.random().toString(36).slice(2)}`
  }
}

export const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

/**
 * iOS 相册偶尔会给出没有扩展名的文件（例如只带 MIME 的 HEIC），
 * 补上扩展名再交给后端校验，避免被当成不支持的类型跳过。
 */
export function withExtension(file: File): File {
  if (/\.[a-z0-9]+$/i.test(file.name)) return file
  let ext = ''
  if (file.type.startsWith('video/')) ext = file.type === 'video/quicktime' ? '.mov' : '.mp4'
  else if (file.type === 'image/heic' || file.type === 'image/heif') ext = '.heic'
  else if (file.type.startsWith('image/')) ext = '.jpg'
  if (!ext) return file
  try {
    return new File([file], `${file.name || 'upload'}${ext}`, {
      type: file.type,
      lastModified: file.lastModified,
    })
  } catch {
    return file
  }
}

export interface BatchItemBuild {
  items: UploadItem[]
  previews: string[]
}

/** 把选中的文件整理成上传队列条目（带校验与图片预览 URL）。 */
export function buildUploadItems(files: File[]): BatchItemBuild {
  const previews: string[] = []
  const items = files.map((file) => {
    const rel = file.webkitRelativePath || undefined
    let previewUrl: string | undefined
    if (IMAGE_EXT_RE.test(file.name) && file.size < PREVIEW_MAX_BYTES) {
      try {
        previewUrl = URL.createObjectURL(file)
        previews.push(previewUrl)
      } catch {
        // ignore
      }
    }
    let error: string | undefined
    if (!MEDIA_EXT_RE.test(file.name)) error = '不支持的文件类型（已跳过）'
    else if (file.size === 0) error = '空文件（已跳过）'
    return {
      id: newId(),
      file,
      relPath: rel,
      previewUrl,
      status: error ? ('error' as const) : ('pending' as const),
      progress: 0,
      error,
    }
  })
  return { items, previews }
}

export interface UploadApiLike {
  file: typeof uploadApi.file
  chunkInit: typeof uploadApi.chunkInit
  chunkAppend: typeof uploadApi.chunkAppend
  chunkComplete: typeof uploadApi.chunkComplete
  chunkCancel: typeof uploadApi.chunkCancel
}

/** 小文件 multipart 上传：网络错误自动重试，4xx/取消不重试。 */
export async function uploadSmallWithRetry(
  file: File,
  relPath: string | undefined,
  hash: string | null,
  signal: AbortSignal,
  onProgress?: (loaded: number, total: number) => void,
  api: Pick<UploadApiLike, 'file'> = uploadApi,
): Promise<UploadResponse> {
  let attempt = 0
  for (;;) {
    if (signal.aborted) throw new UploadError(0, '已取消')
    try {
      return await api.file(file, relPath, {
        hash: hash ?? undefined,
        signal,
        onProgress,
      })
    } catch (e) {
      if (signal.aborted) throw new UploadError(0, '已取消')
      if (e instanceof UploadError && e.status >= 400 && e.status < 500) throw e
      attempt += 1
      if (attempt >= 3) throw e
      await wait(500 * attempt)
    }
  }
}

/** 大文件分片上传：支持断点续传与单片重试（重新 init 对齐服务端偏移）。 */
export async function uploadChunkedWithRetry(
  file: File,
  relPath: string | undefined,
  hash: string | null,
  signal: AbortSignal,
  onProgress?: (loaded: number, total: number) => void,
  api: UploadApiLike = uploadApi,
): Promise<UploadResponse> {
  const fingerprint = `${file.name}:${file.size}:${file.lastModified}`
  const initBody = () => ({
    name: file.name,
    path: relPath,
    size: file.size,
    fingerprint,
    hash: hash ?? undefined,
  })
  /** 初始化带重试：网络抖动 / 5xx / 429 重试，4xx（除 429）直接失败。 */
  const initWithRetry = async () => {
    let attempt = 0
    for (;;) {
      if (signal.aborted) throw new UploadError(0, '已取消')
      try {
        return await api.chunkInit(initBody())
      } catch (e) {
        const status = (e as { status?: number } | null)?.status ?? 0
        if (status >= 400 && status < 500 && status !== 429) throw e
        attempt += 1
        if (attempt >= 3) throw e
        await wait(500 * attempt)
      }
    }
  }
  const init = await initWithRetry()
  let uploadId = init.upload_id
  let offset = init.offset
  let chunkSize = init.chunk_size
  const cancelRemote = () => {
    void api.chunkCancel(uploadId).catch(() => {})
  }
  try {
    onProgress?.(offset, file.size)
    let retries = 0
    while (offset < file.size) {
      if (signal.aborted) {
        cancelRemote()
        throw new UploadError(0, '已取消')
      }
      const end = Math.min(file.size, offset + chunkSize)
      const chunk = file.slice(offset, end)
      const base = offset
      try {
        const res = await api.chunkAppend(uploadId, base, chunk, signal, (loaded) => {
          onProgress?.(Math.min(file.size, base + Math.min(loaded, chunk.size)), file.size)
        })
        offset = res.offset
        retries = 0
        onProgress?.(offset, file.size)
      } catch (e) {
        if (signal.aborted) {
          cancelRemote()
          throw new UploadError(0, '已取消')
        }
        // 409：服务端偏移已前进（例如响应丢失后重试），重新 init 对齐后继续；其它 4xx 不重试
        const status = (e as { status?: number } | null)?.status ?? 0
        if (status > 0 && status < 500 && status !== 429 && status !== 409) throw e
        retries += 1
        if (retries > 4) throw e
        onProgress?.(offset, file.size)
        await wait(500 * retries)
        try {
          const again = await api.chunkInit(initBody())
          uploadId = again.upload_id
          offset = again.offset
          chunkSize = again.chunk_size
          onProgress?.(offset, file.size)
        } catch {
          // 下次循环继续重试当前偏移
        }
      }
    }
    return await api.chunkComplete(uploadId)
  } catch (e) {
    if (signal.aborted) cancelRemote()
    throw e
  }
}
