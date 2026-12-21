import { useEffect, useRef } from 'react'
import { useLocation } from 'react-router-dom'

interface Options {
  /** 列表/详情数据是否已经可以渲染（false 时不恢复，避免把滚动设在加载占位页上） */
  ready: boolean
  /** 不参与恢复（例如从帖子跳到指定锚点/年月跳转） */
  disabled?: boolean
  /** 分页加载：目标位置超出当前已加载高度时继续加载下一页 */
  hasMore?: boolean
  loadingMore?: boolean
  loadMore?: () => void
}

const STORAGE_PREFIX = 'shiguang:scroll:'

/**
 * 记录并恢复某个滚动容器在浏览器历史条目（location.key）里的位置。
 * 从时间轴/合集/帖子进入详情再点「返回」时，回到离开时的滚动位置；
 * 如果是新打开的条目（例如点导航栏进首页），没有记录则保持顶部。
 */
export function useScrollRestoration(
  scrollRef: React.RefObject<HTMLDivElement | null>,
  { ready, disabled = false, hasMore = false, loadingMore = false, loadMore }: Options,
) {
  const location = useLocation()
  const key = `${STORAGE_PREFIX}${location.key}`
  const savedRef = useRef<number | null>(null)
  const restoredRef = useRef(false)
  const latestRef = useRef(0)
  const loadTriesRef = useRef(0)
  const keyRef = useRef(key)
  keyRef.current = key

  const write = (storageKey: string, value: number) => {
    try {
      sessionStorage.setItem(storageKey, String(Math.max(0, Math.round(value))))
    } catch {
      // 无痕模式等场景忽略
    }
  }

  // 切换历史条目时读取对应的保存位置
  useEffect(() => {
    restoredRef.current = false
    loadTriesRef.current = 0
    if (disabled) {
      savedRef.current = null
      return
    }
    let saved = 0
    try {
      saved = Number(sessionStorage.getItem(key) ?? '0')
    } catch {
      saved = 0
    }
    savedRef.current = Number.isFinite(saved) && saved > 1 ? saved : null
  }, [key, disabled])

  // 跟踪滚动位置，并在离开该历史条目时写入 sessionStorage
  useEffect(() => {
    const el = scrollRef.current
    if (!el) return
    const storageKey = key
    latestRef.current = el.scrollTop
    let saveTimer: number | undefined
    const persist = () => {
      // 恢复了保存位置（或本来就没有保存位置）才写回；避免还没恢复就被 0 覆盖
      if (restoredRef.current || savedRef.current === null || latestRef.current > 0) {
        write(storageKey, latestRef.current)
      }
    }
    const onScroll = () => {
      latestRef.current = el.scrollTop
      if (saveTimer !== undefined) return
      saveTimer = window.setTimeout(() => {
        saveTimer = undefined
        persist()
      }, 150)
    }
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      el.removeEventListener('scroll', onScroll)
      if (saveTimer !== undefined) window.clearTimeout(saveTimer)
      persist()
    }
    // key 变化或组件卸载时保存当前条目
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, scrollRef])

  // 数据就绪后恢复滚动位置；虚拟列表内容不够时先触发加载更多
  useEffect(() => {
    if (disabled || !ready) return
    const saved = savedRef.current
    if (saved === null || restoredRef.current) return
    const el = scrollRef.current
    if (!el) return
    const maxScroll = el.scrollHeight - el.clientHeight
    if (maxScroll + 4 < saved && hasMore && !loadingMore && loadTriesRef.current < 24) {
      loadTriesRef.current += 1
      loadMore?.()
      return
    }
    const timer = window.setTimeout(() => {
      const target = Math.min(saved, Math.max(0, el.scrollHeight - el.clientHeight))
      el.scrollTop = target
      latestRef.current = el.scrollTop
      restoredRef.current = true
      // 等布局/虚拟列表测量稳定后再校正一次
      window.requestAnimationFrame(() => {
        if (!restoredRef.current) return
        if (Math.abs(el.scrollTop - target) > 4) {
          el.scrollTop = target
          latestRef.current = el.scrollTop
        }
      })
    }, 80)
    return () => window.clearTimeout(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, disabled, key, hasMore, loadingMore, loadMore])
}
