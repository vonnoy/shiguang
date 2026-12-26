// 手机端「下拉刷新」手势：滚动容器在顶部时继续下拉，超过阈值松手就触发刷新。
//
// 拆成 Hook 的原因：Timeline 组件里原本用 4 个 ref/state + 3 个 touch 回调完成这件事，
// 分散在 30 多行代码里；收拢成一个 Hook 后，组件只需要把 onTouchStart/Move/End 绑到滚动容器上，
// 并把 pull 值拿去渲染下拉指示器。
import { useRef, useState, type RefObject, type TouchEvent } from 'react'

/** 松手时下拉距离超过这个像素值才真正触发刷新 */
export const PULL_READY_PX = 54
/** 下拉指示器最大高度（手感上限：继续拉也不会更高） */
const PULL_MAX_PX = 84

interface UsePullToRefreshOptions {
  /** 时间轴的滚动容器 */
  scrollRef: RefObject<HTMLDivElement | null>
  /** 真正触发刷新时调用（由调用方决定刷新哪些数据） */
  onRefresh: () => void
}

export function usePullToRefresh({ scrollRef, onRefresh }: UsePullToRefreshOptions) {
  // 手指按下时的 clientY（不在顶部或未按下时为 null）
  const pullStartRef = useRef<number | null>(null)
  // 当前下拉距离（像素），0 表示没有下拉
  const [pull, setPull] = useState(0)
  // 刷新冷却：触发后 900ms 内不再重复触发，避免连续松手连发请求
  const refreshingRef = useRef(false)

  const onTouchStart = (e: TouchEvent) => {
    if (scrollRef.current && scrollRef.current.scrollTop <= 0) {
      pullStartRef.current = e.touches[0]?.clientY ?? null
    } else {
      pullStartRef.current = null
    }
  }

  const onTouchMove = (e: TouchEvent) => {
    if (pullStartRef.current === null) return
    const dy = (e.touches[0]?.clientY ?? 0) - pullStartRef.current
    // 只有「向下拉（dy > 0）」且仍在容器顶部时才显示下拉指示器；
    // 乘以 0.45 是阻尼手感，让下拉比手指移动慢一些。
    if (dy > 0 && (scrollRef.current?.scrollTop ?? 0) <= 0) {
      setPull(Math.min(PULL_MAX_PX, dy * 0.45))
    } else {
      setPull(0)
    }
  }

  const onTouchEnd = () => {
    const trigger = pull > PULL_READY_PX && !refreshingRef.current
    pullStartRef.current = null
    setPull(0)
    if (trigger) {
      refreshingRef.current = true
      onRefresh()
      window.setTimeout(() => {
        refreshingRef.current = false
      }, 900)
    }
  }

  return { pull, onTouchStart, onTouchMove, onTouchEnd }
}
