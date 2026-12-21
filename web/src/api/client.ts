// 所有 API 请求的统一入口：拆统一信封 { code, message, data }，失败抛出 ApiError。
// 默认同源；前端独立部署时可设置 VITE_API_BASE。

import { getViewerId } from '../viewer'

const API_BASE = (import.meta.env.VITE_API_BASE ?? '').replace(/\/+$/, '')

/** 后端统一响应信封（与 src/api/response.rs 的 ApiResponse 对应） */
export interface ApiEnvelope<T> {
  code: number
  message: string
  data: T
}

/** 把后端返回的 /api/... 相对地址拼成可请求的 URL */
export function apiUrl(path: string): string {
  if (/^https?:\/\//i.test(path)) return path
  return `${API_BASE}${path}`
}

export class ApiError extends Error {
  readonly status: number
  readonly code: number
  constructor(status: number, code: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

/** 解析响应文本为统一信封；不是信封时返回 null */
function parseEnvelope<T>(text: string): ApiEnvelope<T> | null {
  if (!text) return null
  try {
    const v = JSON.parse(text) as Partial<ApiEnvelope<T>> | null
    if (v && typeof v === 'object' && typeof v.code === 'number' && 'data' in v) {
      return v as ApiEnvelope<T>
    }
  } catch {
    // 非 JSON 响应
  }
  return null
}

export interface ApiRequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'
  /** JSON 请求体 */
  body?: unknown
  /** 整理者后台口令，会放进 X-Admin-Password 请求头 */
  adminPassword?: string
  /** 超时毫秒数，默认 15000 */
  timeoutMs?: number
  /** 外部取消信号 */
  signal?: AbortSignal
  /** 原始请求体（用于二进制上传，如备份导入）；设置后不再做 JSON 序列化 */
  rawBody?: BodyInit
}

const DEFAULT_TIMEOUT_MS = 15000

/** 把查询参数拼成 `?a=1&b=2`；undefined / null / 空字符串自动省略。 */
export function queryString(params: Record<string, string | number | undefined | null>): string {
  const search = new URLSearchParams()
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') {
      search.set(key, String(value))
    }
  }
  const s = search.toString()
  return s ? `?${s}` : ''
}

/** 通用请求：统一拼 API_BASE、拆统一信封、抛 ApiError。 */
export async function apiRequest<T>(path: string, opts: ApiRequestOptions = {}): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  // 设备标识：后端用它做"按设备隐藏"。后台请求带上也无害，后台接口不按它过滤
  headers['X-Viewer-Id'] = getViewerId()
  if (opts.body !== undefined && opts.rawBody === undefined) {
    headers['Content-Type'] = 'application/json'
  }
  if (opts.adminPassword) headers['X-Admin-Password'] = opts.adminPassword

  const controller = new AbortController()
  let timedOut = false
  const timeoutMs = opts.timeoutMs ?? DEFAULT_TIMEOUT_MS
  const timer =
    timeoutMs > 0
      ? globalThis.setTimeout(() => {
          timedOut = true
          controller.abort()
        }, timeoutMs)
      : undefined
  const onAbort = () => controller.abort()
  if (opts.signal) {
    if (opts.signal.aborted) controller.abort()
    else opts.signal.addEventListener('abort', onAbort, { once: true })
  }

  let resp: Response
  try {
    resp = await fetch(apiUrl(path), {
      method: opts.method ?? 'GET',
      headers,
      // 列表/详情始终回源，避免手机浏览器把旧 JSON 缓存下来导致与电脑看到的不一致
      cache: 'no-store',
      // 同源部署用 same-origin；跨域部署（VITE_API_BASE 指向后端）需要 include 才能带上会话 Cookie
      credentials: API_BASE ? 'include' : 'same-origin',
      body:
        opts.rawBody !== undefined
          ? opts.rawBody
          : opts.body !== undefined
            ? JSON.stringify(opts.body)
            : undefined,
      signal: controller.signal,
    })
  } catch {
    if (timedOut) throw new ApiError(0, 0, '请求超时，请稍后重试')
    if (opts.signal?.aborted) throw new ApiError(0, 0, '已取消')
    throw new ApiError(0, 0, '网络错误，请检查连接')
  } finally {
    if (timer !== undefined) globalThis.clearTimeout(timer)
    opts.signal?.removeEventListener('abort', onAbort)
  }
  if (resp.status === 204) return undefined as T

  const envelope = parseEnvelope<T>(await resp.text())
  if (!resp.ok || !envelope || envelope.code !== 0) {
    const message = envelope?.message || `请求失败（${resp.status}）`
    const code = envelope?.code ?? resp.status
    if (resp.status === 401 && message.includes('访问口令') && typeof window !== 'undefined') {
      // 访客会话过期：通知 ViewerGate 重新弹出访问口令验证
      window.dispatchEvent(new Event('shiguang:viewer-auth-required'))
    }
    throw new ApiError(resp.status, code, message)
  }
  return envelope.data
}

const inflightGet = new Map<string, Promise<unknown>>()

/** GET 请求：无取消信号时合并同一路径的并发请求（避免重复拉取）。 */
export function apiGet<T>(path: string, adminPassword?: string, signal?: AbortSignal): Promise<T> {
  if (signal) return apiRequest<T>(path, { adminPassword, signal })
  const key = `${path}\u0000${adminPassword ?? ''}`
  const existing = inflightGet.get(key)
  if (existing) return existing as Promise<T>
  const promise = apiRequest<T>(path, adminPassword ? { adminPassword } : {}).finally(() => {
    inflightGet.delete(key)
  })
  inflightGet.set(key, promise)
  return promise
}

export function apiPost<T>(path: string, body?: unknown, adminPassword?: string): Promise<T> {
  return apiRequest<T>(path, { method: 'POST', body, adminPassword })
}
