import { useCallback, useEffect, useRef, useState } from 'react'
import { mediaApi } from '../api/media'
import type { MediaItem, MediaListResponse } from '../api/types'

const PAGE_SIZE = 60

export type Direction = 'desc' | 'asc'

export interface MediaPageParams {
  cursor?: string | null
  limit?: number
  direction: Direction
}

/** 分页加载函数：默认是时间轴 /api/media，合集页传入 collectionApi.media 的包装 */
export type MediaPageLoader = (
  params: MediaPageParams,
  signal?: AbortSignal,
) => Promise<MediaListResponse>

/**
 * 游标分页（时间轴 / 合集时间轴通用）。
 * - next_cursor 为 null 表示到底了
 * - 切换倒序/正序会清空列表重新拉第一页
 * - 用 requestSeq 丢弃过期响应（快速切换方向时防止旧请求覆盖新结果）
 * - loadPage 需要是稳定引用（useCallback / 模块级函数），否则会重复拉取
 */
export function useInfiniteMedia(
  initialDirection: Direction = 'desc',
  loadPage: MediaPageLoader = mediaApi.list,
) {
  const [direction, setDirection] = useState<Direction>(initialDirection)
  const [items, setItems] = useState<MediaItem[]>([])
  const [nextCursor, setNextCursor] = useState<string | null>(null)
  const [initialLoading, setInitialLoading] = useState(true)
  const [loadingMore, setLoadingMore] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const requestSeq = useRef(0)
  const abortRef = useRef<AbortController | null>(null)

  const load = useCallback(
    async (cursor: string | null, dir: Direction, replace: boolean) => {
      const seq = ++requestSeq.current
      abortRef.current?.abort()
      const controller = new AbortController()
      abortRef.current = controller
      if (replace) {
        setInitialLoading(true)
      } else {
        setLoadingMore(true)
      }
      setError(null)
      try {
        const page = await loadPage(
          { cursor, limit: PAGE_SIZE, direction: dir },
          controller.signal,
        )
        if (seq !== requestSeq.current) return // 过期响应直接丢弃
        setItems((prev) => (replace ? page.items : [...prev, ...page.items]))
        setNextCursor(page.next_cursor)
      } catch (e) {
        if (seq !== requestSeq.current || controller.signal.aborted) return
        setError(e instanceof Error ? e.message : String(e))
      } finally {
        if (seq === requestSeq.current) {
          setInitialLoading(false)
          setLoadingMore(false)
        }
      }
    },
    [loadPage],
  )

  useEffect(() => {
    setItems([])
    setNextCursor(null)
    void load(null, direction, true)
    return () => abortRef.current?.abort()
  }, [direction, load])

  const loadMore = useCallback(() => {
    if (loadingMore || initialLoading || !nextCursor) return
    void load(nextCursor, direction, false)
  }, [loadingMore, initialLoading, nextCursor, direction, load])

  /** 重新从第一页拉（隐藏了某张后刷新用） */
  const reload = useCallback(() => {
    void load(null, direction, true)
  }, [load, direction])

  return {
    items,
    direction,
    setDirection,
    initialLoading,
    loadingMore,
    error,
    hasMore: nextCursor !== null,
    loadMore,
    reload,
  }
}
