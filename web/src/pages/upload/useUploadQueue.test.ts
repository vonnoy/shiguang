// @vitest-environment jsdom
import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { UploadResponse } from '../../api/types'

const { MockUploadError } = vi.hoisted(() => {
  class MockUploadError extends Error {
    status: number
    constructor(status: number, message: string) {
      super(message)
      this.status = status
    }
  }
  return { MockUploadError }
})

const check = vi.fn()
const scanStatus = vi.fn()
const scanTrigger = vi.fn()
const uploadSmallWithRetry = vi.fn()
const uploadChunkedWithRetry = vi.fn()

vi.mock('../../api/upload', () => ({
  UploadError: MockUploadError,
  uploadApi: { check: (...a: unknown[]) => check(...a) },
}))

vi.mock('../../api/discover', () => ({
  discoverApi: {
    scanStatus: (...a: unknown[]) => scanStatus(...a),
    scanTrigger: (...a: unknown[]) => scanTrigger(...a),
  },
}))

vi.mock('./transfer', () => ({
  UPLOAD_CONCURRENCY: 2,
  CHUNK_THRESHOLD: 4 * 1024 * 1024,
  buildUploadItems: (files: File[]) => ({
    items: files.map((file, i) => ({
      id: `u${i}`,
      file,
      status: 'pending' as const,
      progress: 0,
    })),
    previews: files.map((_, i) => `blob:preview-${i}`),
  }),
  uploadSmallWithRetry: (...a: unknown[]) => uploadSmallWithRetry(...a),
  uploadChunkedWithRetry: (...a: unknown[]) => uploadChunkedWithRetry(...a),
}))

import { useUploadQueue } from './useUploadQueue'

interface Deferred<T> {
  promise: Promise<T>
  resolve: (value: T) => void
  reject: (reason?: unknown) => void
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

function okResponse(path: string): UploadResponse {
  return {
    uploaded: [
      {
        original: path,
        path,
        name: path,
        size: 3,
        duplicate: false,
        instant: false,
        media_id: null,
      },
    ],
    errors: [],
    duplicates: 0,
  } as UploadResponse
}

describe('useUploadQueue', () => {
  const onAuthExpired = vi.fn()
  let revokeSpy: ReturnType<typeof vi.spyOn>

  beforeEach(() => {
    vi.clearAllMocks()
    check.mockResolvedValue({ exists: false, file: null })
    scanStatus.mockResolvedValue({
      running: false,
      started_at: 1,
      processed: 0,
      total: 0,
      added: 0,
      updated: 0,
      skipped: 0,
      failed: 0,
      last_error: null,
    })
    scanTrigger.mockResolvedValue({ started: false })
    URL.revokeObjectURL = vi.fn()
    revokeSpy = vi.spyOn(URL, 'revokeObjectURL')
  })

  afterEach(() => {
    revokeSpy.mockRestore()
  })

  function files(n: number): File[] {
    return Array.from(
      { length: n },
      (_, i) => new File(['abc'], `p${i}.jpg`, { type: 'image/jpeg' }),
    )
  }

  it('最多并发 2 个上传任务，全部成功后进入 done 并触发扫描', async () => {
    const pending: Deferred<UploadResponse>[] = []
    uploadSmallWithRetry.mockImplementation(() => {
      const d = deferred<UploadResponse>()
      pending.push(d)
      return d.promise
    })

    const { result } = renderHook(() => useUploadQueue({ onAuthExpired }))
    let run!: Promise<void>
    act(() => {
      run = result.current.beginUpload(files(3))
    })

    await waitFor(() => expect(uploadSmallWithRetry).toHaveBeenCalledTimes(2))
    // 放行第一个，第三个才开始
    await act(async () => {
      pending[0].resolve(okResponse('uploads/a.jpg'))
      await Promise.resolve()
    })
    await waitFor(() => expect(uploadSmallWithRetry).toHaveBeenCalledTimes(3))
    await act(async () => {
      pending[1].resolve(okResponse('uploads/b.jpg'))
      pending[2].resolve(okResponse('uploads/c.jpg'))
      await run
    })

    await waitFor(() => expect(result.current.phase).toBe('done'))
    expect(result.current.summary).toMatchObject({ ok: 3, failed: 0 })
    expect(result.current.items.every((it) => it.status === 'done')).toBe(true)
    expect(scanTrigger).toHaveBeenCalled()
  })

  it('401 时通知重新验证口令，失败项标记为错误', async () => {
    uploadSmallWithRetry.mockRejectedValue(new MockUploadError(401, '需要上传口令'))
    const { result } = renderHook(() => useUploadQueue({ onAuthExpired }))
    await act(async () => {
      await result.current.beginUpload(files(2))
    })
    expect(onAuthExpired).toHaveBeenCalled()
    await waitFor(() => expect(result.current.phase).toBe('done'))
    expect(result.current.summary).toMatchObject({ ok: 0, failed: 2 })
    expect(result.current.items.every((it) => it.status === 'error')).toBe(true)
  })

  it('reset 会中止进行中的上传、回收预览 URL 并阻止旧结果回写', async () => {
    const d = deferred<UploadResponse>()
    uploadSmallWithRetry.mockImplementation(() => d.promise)
    const { result } = renderHook(() => useUploadQueue({ onAuthExpired }))
    let run!: Promise<void>
    act(() => {
      run = result.current.beginUpload(files(1))
    })
    await waitFor(() => expect(uploadSmallWithRetry).toHaveBeenCalled())

    act(() => result.current.reset())
    expect(result.current.phase).toBe('idle')
    expect(result.current.items).toEqual([])
    expect(revokeSpy).toHaveBeenCalledWith('blob:preview-0')

    await act(async () => {
      d.resolve(okResponse('uploads/a.jpg'))
      await run
    })
    expect(result.current.phase).toBe('idle')
    expect(result.current.summary).toBeNull()
  })

  it('retryFailed 只重试失败项，成功后汇总为完成', async () => {
    uploadSmallWithRetry
      .mockRejectedValueOnce(new Error('网络错误'))
      .mockResolvedValue(okResponse('uploads/a.jpg'))
    const { result } = renderHook(() => useUploadQueue({ onAuthExpired }))
    await act(async () => {
      await result.current.beginUpload(files(1))
    })
    await waitFor(() => expect(result.current.phase).toBe('done'))
    expect(result.current.summary).toMatchObject({ ok: 0, failed: 1 })
    expect(result.current.canRetry).toBe(true)

    act(() => result.current.retryFailed())
    await waitFor(() => expect(result.current.phase).toBe('done'))
    await waitFor(() => expect(result.current.summary).toMatchObject({ ok: 1, failed: 0 }))
    expect(result.current.items[0].status).toBe('done')
  })
})
