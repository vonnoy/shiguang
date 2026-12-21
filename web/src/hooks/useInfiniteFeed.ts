import { useCallback, useEffect, useRef, useState } from 'react'
import { feedApi } from '../api/feed'
import type { FeedItem } from '../api/types'

const PAGE_SIZE = 30

export type Direction = 'desc' | 'asc'

/**
 * 首页混合流（媒体 + 帖子）的游标分页。
 * - 传入 anchorMediaId：第一页从这张媒体所在位置开始（帖子详情里"回时间轴看这张"用）
 * - 传入 anchorTs：第一页从该时间点往更旧方向取（时间轴年/月跳转）
 * - 切换倒序/正序会清空重新拉第一页；正序时忽略锚点（从最早开始）
 * - requestSeq 丢弃过期响应
 */
export function useInfiniteFeed(
  initialDirection: Direction = 'desc',
  anchorMediaId?: number,
  anchorTs?: number,
) {
  const [direction, setDirection] = useState<Direction>(initialDirection)
  const [items, setItems] = useState<FeedItem[]>([])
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
      if (replace) setInitialLoading(true)
      else setLoadingMore(true)
      setError(null)
      try {
        const page = await feedApi.list(
          {
            limit: PAGE_SIZE,
            direction: dir,
            ...(replace && dir === 'desc' && anchorMediaId
              ? { anchorMediaId }
              : replace && dir === 'desc' && anchorTs
                ? { anchorTs }
                : cursor
                  ? { cursor }
                  : {}),
          },
          controller.signal,
        )
        if (seq !== requestSeq.current) return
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
    [anchorMediaId, anchorTs],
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
