// 进度条交互：点击 / 拖动 seek（松手才真正跳转，拖动中只更新预览时间），
// 鼠标悬停显示「跳到的时间」气泡。
//
// 指针捕获（setPointerCapture）让手指/鼠标拖出进度条范围后仍能持续收到 move/up 事件，
// 不会因为滑出边界就中断拖拽。
import { type PointerEvent as ReactPointerEvent, type RefObject, useState } from 'react'
import { clamp } from './types'

interface UseProgressBarOptions {
  progressRef: RefObject<HTMLDivElement | null>
  /** 拖拽标志 ref：自动隐藏计时、timeupdate 都靠它判断是否正在拖 */
  draggingRef: RefObject<boolean>
  duration: number
  seekTo: (time: number) => void
  wakeControls: () => void
}

export function useProgressBar({
  progressRef,
  draggingRef,
  duration,
  seekTo,
  wakeControls,
}: UseProgressBarOptions) {
  const [dragging, setDragging] = useState(false)
  // 拖动中显示的时间（松手前不真正 seek）；null 表示没在拖
  const [dragTime, setDragTime] = useState<number | null>(null)
  // 鼠标悬停 / 拖动位置对应的时间，用于气泡预览
  const [hoverTime, setHoverTime] = useState<number | null>(null)

  /** 把指针的 clientX 换算成该位置对应的视频秒数 */
  const timeFromPointer = (clientX: number): number => {
    const el = progressRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    if (rect.width <= 0 || duration <= 0) return 0
    return clamp(((clientX - rect.left) / rect.width) * duration, 0, duration)
  }

  const onProgressDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (duration <= 0) return
    // 阻止冒泡到根节点：否则按下进度条会被当成点击画面（切换播放）
    e.stopPropagation()
    e.preventDefault()
    try {
      e.currentTarget.setPointerCapture(e.pointerId)
    } catch {
      // ignore
    }
    draggingRef.current = true
    setDragging(true)
    const t = timeFromPointer(e.clientX)
    setDragTime(t)
    setHoverTime(t)
  }

  const onProgressMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (duration <= 0) return
    const t = timeFromPointer(e.clientX)
    if (draggingRef.current) {
      setDragTime(t)
      setHoverTime(t)
    } else {
      setHoverTime(t)
    }
  }

  /** commit=true（pointerup）才跳转；pointercancel 只结束拖拽状态不跳 */
  const finishProgress = (e: ReactPointerEvent<HTMLDivElement>, commit: boolean) => {
    if (!draggingRef.current) return
    const t = timeFromPointer(e.clientX)
    draggingRef.current = false
    setDragging(false)
    if (commit) {
      seekTo(t)
      wakeControls()
    }
    setDragTime(null)
    // 触屏没有「悬停」，松手后清掉气泡；鼠标保留直到移出进度条
    if (e.pointerType !== 'mouse') setHoverTime(null)
  }

  return {
    dragging,
    dragTime,
    hoverTime,
    setDragTime,
    setHoverTime,
    onProgressDown,
    onProgressMove,
    finishProgress,
  }
}
