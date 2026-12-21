import { getViewerId } from '../viewer'
import { apiGet, apiPost, apiRequest, apiUrl, type ApiEnvelope } from './client'
import type {
  ChunkInitResponse,
  ChunkProgressResponse,
  UploadCheckResponse,
  UploadResponse,
  UploadSessionStatus,
} from './types'

export interface UploadCallbacks {
  /** 上传进度（字节） */
  onProgress?: (loaded: number, total: number) => void
  /** 客户端预计算的 SHA-256（有则服务端校验内容） */
  hash?: string
  signal?: AbortSignal
}

/** 带 HTTP 状态码的上传错误，便于识别会话过期（401） */
export class UploadError extends Error {
  readonly status: number
  constructor(status: number, message: string) {
    super(message)
    this.name = 'UploadError'
    this.status = status
  }
}

/**
 * 上传单个文件到 `POST /api/upload`（multipart）。
 * 用 XMLHttpRequest 是为了拿到上传进度；relPath 存在时作为 `path` 字段放在文件前（用于文件夹上传保留目录结构）。
 */
function uploadWithXhr(
  file: File,
  relPath: string | undefined,
  cb: UploadCallbacks = {},
): Promise<UploadResponse> {
  return new Promise((resolve, reject) => {
    if (cb.signal?.aborted) {
      reject(new UploadError(0, '已取消'))
      return
    }
    const xhr = new XMLHttpRequest()
    const onAbort = () => xhr.abort()
    const cleanup = () => cb.signal?.removeEventListener('abort', onAbort)
    xhr.open('POST', apiUrl('/api/upload'))
    xhr.setRequestHeader('Accept', 'application/json')
    xhr.setRequestHeader('X-Viewer-Id', getViewerId())
    xhr.upload.onprogress = (e) => {
      if (e.lengthComputable) cb.onProgress?.(e.loaded, e.total)
    }
    xhr.onerror = () => {
      cleanup()
      reject(new UploadError(0, '网络错误，上传中断'))
    }
    xhr.onabort = () => {
      cleanup()
      reject(new UploadError(0, '已取消'))
    }
    xhr.onload = () => {
      cleanup()
      let envelope: ApiEnvelope<UploadResponse> | null = null
      try {
        envelope = JSON.parse(xhr.responseText) as ApiEnvelope<UploadResponse>
      } catch {
        // 非 JSON 响应
      }
      if (xhr.status >= 200 && xhr.status < 300 && envelope && envelope.code === 0) {
        resolve(envelope.data)
      } else {
        reject(new UploadError(xhr.status, envelope?.message || `上传失败（${xhr.status}）`))
      }
    }
    const fd = new FormData()
    if (relPath) fd.append('path', relPath)
    if (cb.hash) fd.append('hash', cb.hash)
    fd.append('files', file, file.name)
    xhr.send(fd)
    if (cb.signal) {
      if (cb.signal.aborted) xhr.abort()
      else cb.signal.addEventListener('abort', onAbort, { once: true })
    }
  })
}

/** 多端上传接口。 */
export const uploadApi = {
  file: uploadWithXhr,

  /** 查询是否需要上传口令以及当前会话是否已认证 */
  session() {
    return apiGet<UploadSessionStatus>('/api/upload/session')
  },

  login(password: string) {
    return apiPost<{ ok: boolean }>('/api/upload/login', { password })
  },

  logout() {
    return apiPost<{ ok: boolean }>('/api/upload/logout')
  },

  /** 秒传预检查：内容哈希已存在则无需上传 */
  check(hash: string) {
    return apiPost<UploadCheckResponse>('/api/upload/check', { hash })
  },

  /** 初始化/恢复分片上传 */
  chunkInit(body: {
    name: string
    path?: string
    size: number
    fingerprint: string
    hash?: string
  }) {
    return apiPost<ChunkInitResponse>('/api/upload/chunk/init', body)
  },

  /** 追加一个分片（原始二进制请求体） */
  async chunkAppend(
    uploadId: string,
    offset: number,
    chunk: Blob,
    signal?: AbortSignal,
  ): Promise<ChunkProgressResponse> {
    let resp: Response
    try {
      resp = await fetch(apiUrl(`/api/upload/chunk/${encodeURIComponent(uploadId)}`), {
        method: 'POST',
        headers: {
          Accept: 'application/json',
          'Content-Type': 'application/octet-stream',
          'X-Chunk-Offset': String(offset),
          'X-Viewer-Id': getViewerId(),
        },
        credentials: 'same-origin',
        cache: 'no-store',
        body: chunk,
        signal,
      })
    } catch {
      if (signal?.aborted) throw new UploadError(0, '已取消')
      throw new UploadError(0, '网络错误，分片上传中断')
    }
    let envelope: ApiEnvelope<ChunkProgressResponse> | null = null
    try {
      envelope = (await resp.json()) as ApiEnvelope<ChunkProgressResponse>
    } catch {
      // 非 JSON
    }
    if (!resp.ok || !envelope || envelope.code !== 0) {
      throw new UploadError(resp.status, envelope?.message || `分片上传失败（${resp.status}）`)
    }
    return envelope.data
  },

  /** 完成分片上传（服务端校验并落盘） */
  chunkComplete(uploadId: string) {
    return apiPost<UploadResponse>(`/api/upload/chunk/${encodeURIComponent(uploadId)}/complete`)
  },

  /** 取消分片上传并清理临时文件 */
  chunkCancel(uploadId: string) {
    return apiRequest<null>(`/api/upload/chunk/${encodeURIComponent(uploadId)}`, {
      method: 'DELETE',
    })
  },
}
