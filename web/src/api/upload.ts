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
/**
 * 分片 XHR 上传：连续多久没有上传进度就判定停滞并中断（交给上层重新 init 对齐偏移续传）。
 * 注意不能设太短：iPhone 相册里的视频（尤其 iCloud 原片）按片读取时，系统需要先从相册 / iCloud
 * 导出对应区间，可能出现几十秒没有任何上传进度的事件；30s 会把正常上传反复中断重试。
 */
const CHUNK_STALL_MS = 120_000

/** 分片数据发完后等待服务端落盘响应的最长时间（服务端只做追加写，正常在毫秒级） */
const CHUNK_RESPONSE_TIMEOUT_MS = 60_000
/** 分片初始化（服务端扫描未完成会话）超时 */
const CHUNK_INIT_TIMEOUT_MS = 30_000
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
    return apiRequest<ChunkInitResponse>('/api/upload/chunk/init', {
      method: 'POST',
      body,
      timeoutMs: CHUNK_INIT_TIMEOUT_MS,
    })
  },

  /**
   * 追加一个分片（原始二进制请求体）。
   * 用 XMLHttpRequest 拿到真实的上传进度，并采用「无进度停滞看门狗」而不是固定总超时：
   * 慢速上行只要字节还在推进就不会被误杀（固定 45s 总超时会把慢网络上的 8MB 分片反复打断）；
   * 只有连续 CHUNK_STALL_MS 没有任何进展、或数据发完后服务端迟迟不响应，才中断并抛出
   * status=0 错误，交给 uploadChunkedWithRetry 重新 init 对齐服务端偏移后续传。
   *
   * iOS Safari 兼容：直接把相册视频的 `File.slice()` 作为 XHR 请求体时，请求体能正常上传完，
   * 但响应永远停在 readyState=3、`onload` 不触发（表现为每片都要等 60s 响应超时才重试）。
   * 因此先把当前分片读入内存再包成内存 Blob 发送（4MB 级别，耗时极短且响应正常返回）。
   */
  async chunkAppend(
    uploadId: string,
    offset: number,
    chunk: Blob,
    signal?: AbortSignal,
    onProgress?: (loaded: number, total: number) => void,
  ): Promise<ChunkProgressResponse> {
    if (signal?.aborted) throw new UploadError(0, '已取消')
    let body: Blob
    try {
      const buffer = await chunk.arrayBuffer()
      if (signal?.aborted) throw new UploadError(0, '已取消')
      body = new Blob([buffer], { type: 'application/octet-stream' })
    } catch (e) {
      if (e instanceof UploadError) throw e
      throw new UploadError(0, '读取分片失败，正在重试')
    }
    return new Promise((resolve, reject) => {
      if (signal?.aborted) {
        reject(new UploadError(0, '已取消'))
        return
      }
      const xhr = new XMLHttpRequest()
      let settled = false
      let stallTimer: ReturnType<typeof setTimeout> | undefined
      let failure: UploadError | null = null
      let phase: 'upload' | 'response' = 'upload'
      const clearStall = () => {
        if (stallTimer !== undefined) {
          clearTimeout(stallTimer)
          stallTimer = undefined
        }
      }
      const cleanup = () => {
        clearStall()
        signal?.removeEventListener('abort', onAbort)
        document.removeEventListener('visibilitychange', onVisible)
      }
      /** 页面从后台 / 锁屏恢复时重置停滞计时，避免挂起期间的计时在恢复瞬间误判超时 */
      const onVisible = () => {
        if (document.visibilityState === 'visible') {
          armStall(phase === 'upload' ? CHUNK_STALL_MS : CHUNK_RESPONSE_TIMEOUT_MS)
        }
      }
      const settle = (fn: () => void) => {
        if (settled) return
        settled = true
        cleanup()
        fn()
      }
      /** 中止请求并立即以 `err` 结束 Promise（不依赖 onabort 事件一定触发） */
      const abortWith = (err: UploadError) => {
        failure = err
        try {
          xhr.abort()
        } catch {
          // ignore
        }
        settle(() => reject(err))
      }
      const armStall = (ms: number) => {
        clearStall()
        if (settled) return
        stallTimer = setTimeout(() => {
          if (settled) return
          abortWith(
            new UploadError(
              0,
              phase === 'upload' ? '分片上传停滞超时，正在重试' : '分片处理超时，正在重试',
            ),
          )
        }, ms)
      }
      const onAbort = () => {
        abortWith(new UploadError(0, '已取消'))
      }
      xhr.open('POST', apiUrl(`/api/upload/chunk/${encodeURIComponent(uploadId)}`))
      xhr.setRequestHeader('Accept', 'application/json')
      xhr.setRequestHeader('Content-Type', 'application/octet-stream')
      xhr.setRequestHeader('X-Chunk-Offset', String(offset))
      xhr.setRequestHeader('X-Viewer-Id', getViewerId())
      xhr.upload.onprogress = (e) => {
        armStall(CHUNK_STALL_MS)
        if (e.lengthComputable) onProgress?.(e.loaded, e.total)
      }
      // 请求体已经发完：切换为等待服务端响应，慢网络下发送阶段不再触发停滞
      xhr.upload.onload = () => {
        phase = 'response'
        onProgress?.(chunk.size, chunk.size)
        armStall(CHUNK_RESPONSE_TIMEOUT_MS)
      }
      xhr.onloadstart = () => {
        phase = 'upload'
        armStall(CHUNK_STALL_MS)
      }
      xhr.onerror = () => {
        settle(() => reject(new UploadError(0, '网络错误，分片上传中断')))
      }
      xhr.onabort = () => {
        settle(() =>
          reject(
            failure ?? new UploadError(0, signal?.aborted ? '已取消' : '分片上传被中断'),
          ),
        )
      }
      xhr.ontimeout = () => {
        settle(() => reject(new UploadError(0, '分片上传超时，正在重试')))
      }
      xhr.onload = () => {
        settle(() => {
          let envelope: ApiEnvelope<ChunkProgressResponse> | null = null
          try {
            envelope = JSON.parse(xhr.responseText) as ApiEnvelope<ChunkProgressResponse>
          } catch {
            // 非 JSON（例如网关错误页），交给下面的状态码分支
          }
          if (xhr.status >= 200 && xhr.status < 300 && envelope && envelope.code === 0) {
            resolve(envelope.data)
          } else {
            reject(
              new UploadError(
                xhr.status,
                envelope?.message || `分片上传失败（${xhr.status}）`,
              ),
            )
          }
        })
      }
      armStall(CHUNK_STALL_MS)
      document.addEventListener('visibilitychange', onVisible)
      xhr.send(body)
      if (signal) {
        if (signal.aborted) onAbort()
        else signal.addEventListener('abort', onAbort, { once: true })
      }
    })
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
