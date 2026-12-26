// 控制层显隐：播放中一段时间不动就自动隐藏；鼠标移动 / 按键 / 点击时重新唤醒并重新计时。
//
// 计时器 id 放在 ref 里（改它不触发渲染）。scheduleHide 到期时会再确认一次：
// 「视频真的在播、没有悬停/聚焦在控制层、没有在拖进度条」才隐藏——暂停时控制层必须一直可见。
import { useCallback, useEffect, useRef, useState, type RefObject } from 'react'
import { HIDE_DELAY_MS } from './types'

interface UseUiVisibilityOptions {
  videoRef: RefObject<HTMLVideoElement | null>
  /** 正在拖进度条（true 时不自动隐藏） */
  draggingRef: RefObject<boolean>
  /** 鼠标悬停 / 键盘聚焦在控制层上（true 时不自动隐藏） */
  interactingRef: RefObject<boolean>
}

export function useUiVisibility({
  videoRef,
  draggingRef,
  interactingRef,
}: UseUiVisibilityOptions) {
  const [uiVisible, setUiVisible] = useState(true)
  const hideTimerRef = useRef<number | undefined>(undefined)

  /** 取消待执行的自动隐藏计时（例如视频暂停了，控制层应该立刻保持显示） */
  const cancelHide = useCallback(() => {
    if (hideTimerRef.current !== undefined) window.clearTimeout(hideTimerRef.current)
  }, [])

  /** 延迟 delay 毫秒后隐藏控制层；期间再次调用会重置计时 */
  const scheduleHide = useCallback(
    (delay = HIDE_DELAY_MS) => {
      cancelHide()
      hideTimerRef.current = window.setTimeout(() => {
        const v = videoRef.current
        if (v && !v.paused && !v.ended && !interactingRef.current && !draggingRef.current) {
          setUiVisible(false)
        }
      }, delay)
    },
    [videoRef, draggingRef, interactingRef, cancelHide],
  )

  /** 用户一有操作就调用：显示控制层并重新计时（正在悬停/聚焦时交给交互结束去计时） */
  const wakeControls = useCallback(() => {
    setUiVisible(true)
    if (!interactingRef.current) scheduleHide()
  }, [interactingRef, scheduleHide])

  // 组件卸载时清掉残留计时器，避免卸载后还调用 setState
  useEffect(() => () => cancelHide(), [cancelHide])

  return { uiVisible, setUiVisible, scheduleHide, cancelHide, wakeControls }
}
