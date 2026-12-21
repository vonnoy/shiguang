import { useCallback, useEffect, useRef, useState } from 'react'
import { apiUrl } from '../api/client'
import { mediaApi } from '../api/media'
import type { MediaItem } from '../api/types'

/** 连续网络错误达到上限后停止轮询，交给用户手动重试 */
const MAX_NETWORK_ERRORS = 20
const POLL_MS = 900

interface ViewState {
  id: number
  status: 'pending' | 'ready' | 'failed'
  progress: number | null
  error?: string
}

/**
 * 给浏览器不能直接显示的媒体（HEIC 照片 / HEVC 视频等）准备显示代理。
 * - view_state === 'ready'：直接用 view_url
 * - view_state === 'pending'：幂等调 POST /api/media/{id}/prepare，然后每 900ms 轮询直到 ready
 * - 返回 view_state === 'failed'（后端失败冷却期内）：停止轮询并返回 error，可调用 retry() 带 force 重试
 * 返回 { ready, pending, failed, error, progress, url, retry }；ready 为 false 时不要直接把 url 塞进 <img>/<video>。
 */
export function useViewUrl(
  item: Pick<MediaItem, 'id' | 'view_url' | 'view_state'> | null | undefined,
) {
  const itemId = item?.id
  const itemState = item?.view_state
  const [state, setState] = useState<ViewState | null>(null)
  const [retryTick, setRetryTick] = useState(0)
  const forceRef = useRef(false)

  useEffect(() => {
    if (itemId === undefined) return
    if (itemState === 'ready') {
      setState({ id: itemId, status: 'ready', progress: null })
      return
    }
    let cancelled = false
    let timer: number | undefined
    let networkErrors = 0
    let force = forceRef.current
    forceRef.current = false
    setState({ id: itemId, status: 'pending', progress: null })

    const poll = async () => {
      try {
        const res = await mediaApi.prepare(itemId, force)
        force = false
        if (cancelled) return
        networkErrors = 0
        if (res.view_state === 'ready') {
          setState({ id: itemId, status: 'ready', progress: null })
          return
        }
        if (res.view_state === 'failed') {
          setState({
            id: itemId,
            status: 'failed',
            progress: null,
            error: res.error || '预览生成失败',
          })
          return
        }
        setState({
          id: itemId,
          status: 'pending',
          progress: typeof res.progress === 'number' ? res.progress : null,
        })
      } catch {
        if (cancelled) return
        networkErrors += 1
        if (networkErrors >= MAX_NETWORK_ERRORS) {
          setState({
            id: itemId,
            status: 'failed',
            progress: null,
            error: '网络异常，无法获取预览状态',
          })
          return
        }
      }
      if (!cancelled) timer = window.setTimeout(() => void poll(), POLL_MS)
    }
    void poll()
    return () => {
      cancelled = true
      if (timer !== undefined) window.clearTimeout(timer)
    }
  }, [itemId, itemState, retryTick])

  const retry = useCallback(() => {
    forceRef.current = true
    setRetryTick((n) => n + 1)
  }, [])

  const current = itemId !== undefined && state?.id === itemId ? state : null
  const ready = itemId !== undefined && (itemState === 'ready' || current?.status === 'ready')
  const failed = itemId !== undefined && itemState !== 'ready' && current?.status === 'failed'
  const pending = itemId !== undefined && !ready && !failed

  return {
    ready,
    pending,
    failed,
    error: failed ? current?.error : undefined,
    progress: itemState === 'ready' ? null : (current?.progress ?? null),
    url: item ? apiUrl(item.view_url) : '',
    retry,
  }
}
