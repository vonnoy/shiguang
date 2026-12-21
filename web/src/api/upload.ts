import { getViewerId } from '../viewer'
import { apiGet, apiPost, apiRequest, apiUrl, type ApiEnvelope } from './client'
import type {
  ChunkInitResponse,
  ChunkProgressResponse,
  UploadCheckResponse,
  UploadResponse,
  UploadSessionStatus,
} from './types'

/** 小文件 XHR 上传：连续多久没有任何进度事件就判定停滞并中断（交给上层自动重试） */
const XHR_STALL_MS = 30_000
/** 单个分片（默认 8MB）上传完成的最长等待时间，超时中断后由分片重试逻辑续传 */
const CHUNK_TIMEOUT_MS = 45_000
/** 分片完成（服务端要对整文件做 SHA-256 校验与落盘）允许的较长等待时间 */
const CHUNK_COMPLETE_TIMEOUT_MS = 5 * 60_000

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
 * 自带停滞看门狗：上传/下载进度长时间没有任何推进时主动中断并报错（status=0，可重试），
 * 避免网络抖动或服务端异常时 Promise 永不 settle 导致整个上传队列卡死。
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
    let settled = false
    let stallTimer: ReturnType<typeof setTimeout> | undefined
    const clearStall = () => {
      if (stallTimer !== undefined) {
        clearTimeout(stallTimer)
        stallTimer = undefined
      }
    }
    const cleanup = () => {
      clearStall()
      cb.signal?.removeEventListener('abort', onAbort)
    }
    const settle = (fn: () => void) => {
      if (settled) return
      settled = true
      cleanup()
      fn()
    }
    /** 每次有进展就重置停滞计时器 */
    const armStall = () => {
      clearStall()
      if (settled) return
      stallTimer = setTimeout(() => {
        if (settled) return
        settle(() => reject(new UploadError(0, '上传停滞超时，已自动重试')))
        try {
          xhr.abort()
        } catch {
          // ignore
        }
      }, XHR_STALL_MS)
    }
    const onAbort = () => {
      try {
        xhr.abort()
      } catch {
        // ignore
      }
    }
    xhr.open('POST', apiUrl('/api/upload'))
    xhr.setRequestHeader('Accept', 'application/json')
    xhr.setRequestHeader('X-Viewer-Id', getViewerId())
    xhr.upload.onprogress = (e) => {
      armStall()
      if (e.lengthComputable) cb.onProgress?.(e.loaded, e.total)
    }
    xhr.onloadstart = () => armStall()
    xhr.onprogress = () => armStall()
    xhr.onerror = () => {
      settle(() => reject(new UploadError(0, '网络错误，上传中断')))
    }
    xhr.onabort = () => {
      settle(() => reject(new UploadError(0, cb.signal?.aborted ? '已取消' : '上传被中断')))
    }
    xhr.ontimeout = () => {
      settle(() => reject(new UploadError(0, '上传超时，已自动重试')))
    }
    xhr.onload = () => {
      settle(() => {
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
      })
    }
    const fd = new FormData()
    if (relPath) fd.append('path', relPath)
    if (cb.hash) fd.append('hash', cb.hash)
    fd.append('files', file, file.name)
    armStall()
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

  /**
   * 追加一个分片（原始二进制请求体）。
   * 单次分片请求带超时（默认 45s）：网络卡死或服务端不响应时主动中断并抛出 status=0 错误，
   * 由 uploadChunkedWithRetry 重新 init 对齐服务端偏移后续传，而不是让队列无限等待。
   */
  async chunkAppend(
    uploadId: string,
    offset: number,
    chunk: Blob,
    signal?: AbortSignal,
    timeoutMs = CHUNK_TIMEOUT_MS,
  ): Promise<ChunkProgressResponse> {
    const controller = new AbortController()
    let timedOut = false
    const onAbort = () => controller.abort()
    if (signal) {
      if (signal.aborted) controller.abort()
      else signal.addEventListener('abort', onAbort, { once: true })
    }
    const timer = setTimeout(() => {
      timedOut = true
      controller.abort()
    }, timeoutMs)
    let resp: Response
    let envelope: ApiEnvelope<ChunkProgressResponse> | null = null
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
        signal: controller.signal,
      })
      try {
        envelope = (await resp.json()) as ApiEnvelope<ChunkProgressResponse>
      } catch {
        if (timedOut) throw new UploadError(0, '分片上传超时，正在重试')
        // 非 JSON（例如网关错误页），交给下面的状态码分支
      }
    } catch (e) {
      if (e instanceof UploadError) throw e
      if (signal?.aborted) throw new UploadError(0, '已取消')
      if (timedOut) throw new UploadError(0, '分片上传超时，正在重试')
      throw new UploadError(0, '网络错误，分片上传中断')
    } finally {
      clearTimeout(timer)
      signal?.removeEventListener('abort', onAbort)
    }
    if (!resp.ok || !envelope || envelope.code !== 0) {
      throw new UploadError(resp.status, envelope?.message || `分片上传失败（${resp.status}）`)
    }
    return envelope.data
  },

  /** 完成分片上传（服务端校验并落盘；大文件哈希校验较慢，给足 5 分钟） */
  chunkComplete(uploadId: string) {
    return apiRequest<UploadResponse>(`/api/upload/chunk/${encodeURIComponent(uploadId)}/complete`, {
      method: 'POST',
      timeoutMs: CHUNK_COMPLETE_TIMEOUT_MS,
    })
  },

  /** 取消分片上传并清理临时文件 */
  chunkCancel(uploadId: string) {
    return apiRequest<null>(`/api/upload/chunk/${encodeURIComponent(uploadId)}`, {
      method: 'DELETE',
    })
  },
}
