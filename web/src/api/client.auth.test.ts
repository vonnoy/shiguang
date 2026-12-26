// @vitest-environment jsdom
// apiRequest 的取消 / 超时 / 非信封响应 / 访客口令过期事件（需要 window，所以跑在 jsdom 环境）。
import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiError, apiRequest } from './client'

describe('apiRequest 异常与取消分支', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('请求超时抛出「请求超时」', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn((_url: string, init: RequestInit) => {
        return new Promise((_resolve, reject) => {
          init.signal?.addEventListener('abort', () => reject(new Error('aborted')))
        })
      }),
    )
    await expect(apiRequest('/api/demo', { timeoutMs: 10 })).rejects.toMatchObject({
      status: 0,
      message: '请求超时，请稍后重试',
    })
  })

  it('外部 AbortSignal 取消抛出「已取消」', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn((_url: string, init: RequestInit) => {
        return new Promise((_resolve, reject) => {
          init.signal?.addEventListener('abort', () => reject(new Error('aborted')))
        })
      }),
    )
    const controller = new AbortController()
    const pending = apiRequest('/api/demo', { signal: controller.signal })
    controller.abort()
    await expect(pending).rejects.toMatchObject({ status: 0, message: '已取消' })
  })

  it('200 但不是统一信封时抛出 ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('<html>not json</html>', { status: 200 })),
    )
    try {
      await apiRequest('/api/demo')
      expect.unreachable('应当抛错')
    } catch (e) {
      expect(e).toBeInstanceOf(ApiError)
      expect(e).toMatchObject({ status: 200, message: '请求失败（200）' })
    }
  })

  it('访客口令过期（401 且包含「访问口令」）会派发重新验证事件', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(JSON.stringify({ code: 40101, message: '需要访问口令', data: null }), {
            status: 401,
          }),
      ),
    )
    const listener = vi.fn()
    window.addEventListener('shiguang:viewer-auth-required', listener)
    await expect(apiRequest('/api/media')).rejects.toMatchObject({ status: 401 })
    expect(listener).toHaveBeenCalledTimes(1)
    window.removeEventListener('shiguang:viewer-auth-required', listener)
  })

  it('204 无内容返回 undefined', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(null, { status: 204 })),
    )
    await expect(apiRequest('/api/demo')).resolves.toBeUndefined()
  })
})
