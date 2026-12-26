// @vitest-environment jsdom
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { MediaItem } from '../api/types'
import { type MediaPageLoader, useInfiniteMedia } from './useInfiniteMedia'

function media(id: number): MediaItem {
  return { id } as unknown as MediaItem
}

describe('useInfiniteMedia', () => {
  it('排序方向切换时参数随之变化，loadMore 不重复拉取', async () => {
    const loader = vi.fn<MediaPageLoader>(async ({ direction, cursor }) => {
      if (direction === 'desc' && !cursor) {
        return { items: [media(1)], next_cursor: 'c1' }
      }
      if (direction === 'desc') {
        return { items: [media(2)], next_cursor: null }
      }
      return { items: [media(9)], next_cursor: null }
    })

    const { result } = renderHook(() => useInfiniteMedia('desc', loader))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    expect(result.current.items.map((i) => i.id)).toEqual([1])
    expect(result.current.hasMore).toBe(true)

    act(() => result.current.loadMore())
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([1, 2]))
    expect(result.current.hasMore).toBe(false)
    const callsAfterLoadMore = loader.mock.calls.length
    // 已经到底：再点 loadMore 不应发请求
    act(() => result.current.loadMore())
    expect(loader.mock.calls.length).toBe(callsAfterLoadMore)

    act(() => result.current.setDirection('asc'))
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([9]))
    expect(loader.mock.calls.at(-1)?.[0]).toMatchObject({ direction: 'asc', cursor: null })
  })

  it('loader 抛错时设置 error 且不卡在 loading', async () => {
    const loader = vi.fn<MediaPageLoader>(async () => {
      throw new Error('加载失败')
    })
    const { result } = renderHook(() => useInfiniteMedia('desc', loader))
    await waitFor(() => expect(result.current.initialLoading).toBe(false))
    expect(result.current.error).toBe('加载失败')
    expect(result.current.loadingMore).toBe(false)
  })

  it('reload 从第一页重新拉取', async () => {
    let n = 0
    const loader = vi.fn<MediaPageLoader>(async () => {
      n += 1
      return { items: [media(n)], next_cursor: null }
    })
    const { result } = renderHook(() => useInfiniteMedia('desc', loader))
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([1]))

    act(() => result.current.reload())
    await waitFor(() => expect(result.current.items.map((i) => i.id)).toEqual([2]))
  })
})
