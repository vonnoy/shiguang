import { useEffect, useState } from 'react'
import { homeApi } from '../api/home'
import type { HomeOverview } from '../api/types'

/**
 * 首页聚合数据（今天/最近、那年今日、新入库横幅）。
 * 定时轮询：新文件被监听器扫进库后，首页顶部的横幅和"今天"区块会自动更新，不用手动刷新页面。
 * 上一次请求结束之后再排下一次（setTimeout 链），不会请求堆积。
 */
export function useHome(pollMs = 8000) {
  const [overview, setOverview] = useState<HomeOverview | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [reloadSeq, setReloadSeq] = useState(0)

  useEffect(() => {
    let cancelled = false
    let timer: number | undefined
    let errorCount = 0

    const schedule = (delay: number) => {
      if (timer !== undefined) window.clearTimeout(timer)
      timer = window.setTimeout(() => void load(), delay)
    }

    const load = async () => {
      if (cancelled || document.hidden) return
      let failed = false
      try {
        const data = await homeApi.overview()
        if (!cancelled) {
          setOverview(data)
          setError(null)
          errorCount = 0
        }
      } catch (e) {
        failed = true
        errorCount = Math.min(errorCount + 1, 4)
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      } finally {
        if (!cancelled) {
          // 失败时指数退避（最长 60 秒），成功后恢复正常轮询间隔
          const delay = failed ? Math.min(pollMs * 2 ** errorCount, 60000) : pollMs
          schedule(delay)
        }
      }
    }

    const onVisibility = () => {
      if (document.hidden) {
        if (timer !== undefined) {
          window.clearTimeout(timer)
          timer = undefined
        }
      } else {
        errorCount = 0
        void load()
      }
    }

    document.addEventListener('visibilitychange', onVisibility)
    if (!document.hidden) void load()
    return () => {
      cancelled = true
      document.removeEventListener('visibilitychange', onVisibility)
      if (timer !== undefined) window.clearTimeout(timer)
    }
  }, [pollMs, reloadSeq])

  /** 立刻重新拉一次（隐藏了某张后刷新用） */
  const reload = () => setReloadSeq((n) => n + 1)

  return { overview, error, reload }
}
