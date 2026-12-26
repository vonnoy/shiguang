/**
 * 全局上传队列 Provider：
 * 上传状态与执行中的请求放在路由之上，切换页面（例如上传中回到首页再切回来）
 * 不会卸载组件、不会中止上传、也不会触发 DELETE /api/upload/chunk/{id}。
 * 正在上传 / 整理时，在非上传页以悬浮进度胶囊提示，点击可回到上传页。
 */

import { ChevronRight } from 'lucide-react'
import { createContext, type ReactNode, useCallback, useContext, useEffect, useState } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { useUploadQueue } from './useUploadQueue'

type UploadQueueState = ReturnType<typeof useUploadQueue>

interface UploadQueueContextValue extends UploadQueueState {
  /** 上传过程中收到 401：通知上传页重新要求口令 */
  authExpired: boolean
  clearAuthExpired: () => void
}

const UploadQueueContext = createContext<UploadQueueContextValue | null>(null)

interface WakeLockSentinelLike {
  release: () => Promise<void>
}

type NavigatorWithWakeLock = Navigator & {
  wakeLock?: { request: (type: 'screen') => Promise<WakeLockSentinelLike> }
}

export function UploadQueueProvider({ children }: { children: ReactNode }) {
  const [authExpired, setAuthExpired] = useState(false)
  const queue = useUploadQueue({ onAuthExpired: () => setAuthExpired(true) })
  const clearAuthExpired = useCallback(() => setAuthExpired(false), [])

  // 上传期间请求屏幕常亮（Screen Wake Lock）：iOS Safari 在锁屏 / 切到后台时会暂停页面网络上传，
  // 保持屏幕常亮可以避免自动锁屏导致上传停住；不支持或不可见时静默跳过。
  useEffect(() => {
    if (!queue.busy) return
    const nav = navigator as NavigatorWithWakeLock
    if (!nav.wakeLock) return
    let cancelled = false
    let sentinel: WakeLockSentinelLike | null = null
    const acquire = () => {
      if (cancelled || document.visibilityState !== 'visible') return
      nav
        .wakeLock!.request('screen')
        .then((s) => {
          if (cancelled) {
            void s.release().catch(() => {})
            return
          }
          sentinel = s
        })
        .catch(() => {})
    }
    acquire()
    const onVisible = () => {
      if (document.visibilityState === 'visible') acquire()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      cancelled = true
      document.removeEventListener('visibilitychange', onVisible)
      if (sentinel) void sentinel.release().catch(() => {})
    }
  }, [queue.busy])

  return (
    <UploadQueueContext.Provider value={{ ...queue, authExpired, clearAuthExpired }}>
      {children}
      <UploadQueueDock />
    </UploadQueueContext.Provider>
  )
}

export function useUploadQueueContext(): UploadQueueContextValue {
  const ctx = useContext(UploadQueueContext)
  if (!ctx) throw new Error('useUploadQueueContext 必须在 UploadQueueProvider 内使用')
  return ctx
}

/** 离开上传页后仍在上传 / 整理时的全局悬浮进度胶囊（窗口上方居中）。 */
function UploadQueueDock() {
  const queue = useContext(UploadQueueContext)
  const location = useLocation()
  const navigate = useNavigate()
  if (!queue || !queue.busy || location.pathname === '/upload') return null
  const scanning = queue.phase === 'scanning'
  const total = queue.items.length
  const finished = queue.doneCount + queue.errorCount
  const scanTotal = queue.scan?.total ?? 0
  const indeterminate = scanning && scanTotal === 0
  const percent = scanning ? (scanTotal > 0 ? queue.scanPercent : 0) : queue.percent
  const title = scanning ? '正在整理照片与视频' : `正在上传 ${queue.percent}%`
  const meta = scanning
    ? scanTotal > 0
      ? `已整理 ${queue.scan?.processed ?? 0}/${scanTotal} 项 · 点击查看`
      : '上传完成，正在入库 · 点击查看'
    : `${finished}/${total} 项 · 点击查看`
  return (
    <button
      type="button"
      className="upload-pill"
      onClick={() => navigate('/upload')}
      aria-label={`${title}，${meta.replace(' · 点击查看', '')}，点击返回上传页面`}
    >
      <span className="upload-pill__spinner" aria-hidden="true" />
      <span className="upload-pill__body">
        <span className="upload-pill__title">{title}</span>
        <span className="upload-pill__meta">{meta}</span>
      </span>
      <span className="upload-pill__progress" aria-hidden="true">
        <i
          className={indeterminate ? 'is-indeterminate' : undefined}
          style={indeterminate ? undefined : { width: `${percent}%` }}
        />
      </span>
      <ChevronRight
        className="upload-pill__chevron"
        size={16}
        strokeWidth={2.2}
        aria-hidden="true"
      />
    </button>
  )
}
