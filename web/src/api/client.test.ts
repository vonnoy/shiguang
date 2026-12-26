import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiError, apiRequest, queryString } from './client'

describe('queryString', () => {
  it('skips empty values and encodes', () => {
    expect(queryString({ a: 1, b: '', c: undefined, d: null, e: '小 猫' })).toBe(
      '?a=1&e=%E5%B0%8F+%E7%8C%AB',
    )
    expect(queryString({})).toBe('')
  })
})

describe('apiRequest', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('unwraps the response envelope', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(JSON.stringify({ code: 0, message: 'ok', data: { x: 1 } }), { status: 200 }),
      ),
    )
    await expect(apiRequest<{ x: number }>('/api/demo')).resolves.toEqual({ x: 1 })
  })

  it('throws ApiError with backend message and code', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(JSON.stringify({ code: 40101, message: '口令不对', data: null }), {
            status: 401,
          }),
      ),
    )
    await expect(apiRequest('/api/admin/session')).rejects.toMatchObject({
      name: 'ApiError',
      status: 401,
      code: 40101,
      message: '口令不对',
    })
    try {
      await apiRequest('/api/admin/session')
    } catch (e) {
      expect(e).toBeInstanceOf(ApiError)
    }
  })

  it('maps network failures to ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => Promise.reject(new Error('boom'))),
    )
    await expect(apiRequest('/api/demo')).rejects.toMatchObject({
      status: 0,
      message: '网络错误，请检查连接',
    })
  })
})
