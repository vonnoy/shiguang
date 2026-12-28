import { useCallback, useEffect, useRef, useState } from 'react'

export type Direction = 'desc' | 'asc'

export interface CursorPage<T> {
  items: T[]
  next_cursor: string | null
}

/** 加载一页数据：cursor 为 null 表示第一页；signal 用于取消过期请求 */
export type PageLoader<T> = (
  cursor: string | null,
  direction: Direction,
  signal: AbortSignal,
) => Promise<CursorPage<T>>

type LoadMode = 'initial' | 'replace' | 'more'

/**
 * 游标分页的公共实现（首页混合流 / 时间轴 / 合集时间轴共用）。
 * - next_cursor 为 null 表示到底了
 * - 切换方向会清空列表并回到首屏 loading
 * - reload（隐藏 / 新照片刷新）原地替换列表：已有内容时不回到 loading 态，
 *   避免列表整块卸载重建导致虚拟滚动测量错位与闪烁
 * - requestSeq 丢弃过期响应；新请求会 abort 上一个进行中的请求
 * - loadPage 需要是稳定引用（useCallback / 模块级函数），否则会重新拉取第一页
 */
export function useCursorPager<T>(initialDirection: Direction, loadPage: PageLoader<T>) {
  const [direction, setDirection] = useState<Direction>(initialDirection)
  const [items, setItems] = useState<T[]>([])
  const [nextCursor, setNextCursor] = useState<string | null>(null)
  const [initialLoading, setInitialLoading] = useState(true)
  const [loadingMore, setLoadingMore] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const requestSeq = useRef(0)
  const abortRef = useRef<AbortController | null>(null)
  // 是否已经成功拿到过首屏数据（决定 reload 是原地替换还是首屏 loading）
  const loadedRef = useRef(false)

  const load = useCallback(
    async (cursor: string | null, dir: Direction, mode: LoadMode) => {
      const seq = ++requestSeq.current
      abortRef.current?.abort()
      const controller = new AbortController()
      abortRef.current = controller
      if (mode === 'initial') setInitialLoading(true)
      else if (mode === 'more') setLoadingMore(true)
      setError(null)
      try {
        const page = await loadPage(cursor, dir, controller.signal)
        if (seq !== requestSeq.current) return // 过期响应直接丢弃
        loadedRef.current = true
        setItems((prev) => (mode === 'more' ? [...prev, ...page.items] : page.items))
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
    loadedRef.current = false
    setItems([])
    setNextCursor(null)
    void load(null, direction, 'initial')
    return () => abortRef.current?.abort()
  }, [direction, load])

  const loadMore = useCallback(() => {
    if (loadingMore || initialLoading || !nextCursor) return
    void load(nextCursor, direction, 'more')
  }, [loadingMore, initialLoading, nextCursor, direction, load])

  /** 重新从第一页拉（隐藏了某张 / 新照片刷新用）；列表已有内容时原地替换不闪 loading */
  const reload = useCallback(() => {
    void load(null, direction, loadedRef.current ? 'replace' : 'initial')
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
