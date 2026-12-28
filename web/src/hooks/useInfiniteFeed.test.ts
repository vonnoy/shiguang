// @vitest-environment jsdom
import { act, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { FeedItem } from '../api/types'

const list = vi.fn()

vi.mock('../api/feed', () => ({
  feedApi: { list: (...a: unknown[]) => list(...a) },
}))

import { useInfiniteFeed } from './useInfiniteFeed'

interface Deferred<T> {
  promise: Promise<T>
  resolve: (value: T) => void
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((res) => {
    resolve = res
  })
  return { promise, resolve }
}

function page(ids: number[], nextCursor: string | null) {
  return {
    items: ids.map((id) => ({ type: 'media', id }) as unknown as FeedItem),
    next_cursor: nextCursor,
  }
}

describe('useInfiniteFeed', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('首屏加载后 loadMore 用游标追加下一页，到底后 hasMore 为 false', async () => {
    list.mockResolvedValueOnce(page([1, 2], 'cursor-1')).mockResolvedValueOnce(page([3], null))
    const { result } = renderHook(() => useInfiniteFeed('desc'))

    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    expect(result.current.items.map((i) => i.id)).toEqual([1, 2])
    expect(result.current.hasMore).toBe(true)

    act(() => result.current.loadMore())
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([1, 2, 3]))
    expect(list).toHaveBeenLastCalledWith(
      expect.objectContaining({ cursor: 'cursor-1', direction: 'desc' }),
      expect.any(AbortSignal),
    )
    expect(result.current.hasMore).toBe(false)
  })

  it('切换排序方向会清空列表、从第一页重新拉，并带上 anchor 参数', async () => {
    list.mockResolvedValue(page([1], null))
    const { result } = renderHook(() => useInfiniteFeed('desc', 42))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    expect(list).toHaveBeenLastCalledWith(
      expect.objectContaining({ anchorMediaId: 42, direction: 'desc' }),
      expect.any(AbortSignal),
    )

    act(() => result.current.setDirection('asc'))
    await waitFor(() => expect(result.current.direction).toBe('asc'))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    const lastParams = list.mock.calls.at(-1)?.[0]
    expect(lastParams).toMatchObject({ direction: 'asc' })
    // 正序时忽略锚点
    expect(lastParams).not.toHaveProperty('anchorMediaId')
  })

  it('过期响应会被丢弃（快速切换方向时旧请求不覆盖新结果）', async () => {
    const first = deferred<ReturnType<typeof page>>()
    const second = deferred<ReturnType<typeof page>>()
    list.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise)

    const { result } = renderHook(() => useInfiniteFeed('desc'))
    await waitFor(() => expect(list).toHaveBeenCalledTimes(1))

    act(() => result.current.setDirection('asc'))
    await waitFor(() => expect(list).toHaveBeenCalledTimes(2))

    // 新请求先返回
    await act(async () => {
      second.resolve(page([20], null))
    })
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([20]))

    // 旧请求后返回：应被 requestSeq 丢弃
    await act(async () => {
      first.resolve(page([10], null))
    })
    expect(result.current.items.map((i) => i.id)).toEqual([20])
  })

  it('请求失败时记录 error 并结束 loading', async () => {
    list.mockRejectedValue(new Error('服务不可用'))
    const { result } = renderHook(() => useInfiniteFeed('desc'))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    expect(result.current.error).toBe('服务不可用')
    expect(result.current.items).toEqual([])
  })

  it('reload 原地替换列表：已有内容时不回到 initialLoading，避免列表卸载重建', async () => {
    list.mockResolvedValueOnce(page([1, 2], null))
    const { result } = renderHook(() => useInfiniteFeed('desc'))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))

    const next = deferred<ReturnType<typeof page>>()
    list.mockReturnValueOnce(next.promise)
    act(() => result.current.reload())
    await waitFor(() => expect(list).toHaveBeenCalledTimes(2))
    // 新数据到达前仍保留旧列表，且不显示首屏加载态
    expect(result.current.initialLoading).toBe(false)
    expect(result.current.items.map((i) => i.id)).toEqual([1, 2])

    await act(async () => {
      next.resolve(page([3, 1, 2], null))
    })
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([3, 1, 2]))
    expect(result.current.initialLoading).toBe(false)
  })
})
