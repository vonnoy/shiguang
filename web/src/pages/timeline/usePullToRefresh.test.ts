// @vitest-environment jsdom
import { act, renderHook } from '@testing-library/react'
import type { RefObject, TouchEvent } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { PULL_READY_PX, usePullToRefresh } from './usePullToRefresh'

function touchEvent(clientY: number): TouchEvent {
  return { touches: [{ clientY }] } as unknown as TouchEvent
}

describe('usePullToRefresh', () => {
  let scrollEl: HTMLDivElement
  let scrollRef: RefObject<HTMLDivElement | null>

  beforeEach(() => {
    vi.useFakeTimers()
    scrollEl = document.createElement('div')
    Object.defineProperty(scrollEl, 'scrollTop', { value: 0, writable: true })
    scrollRef = { current: scrollEl }
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('顶部下拉超过阈值才触发刷新', () => {
    const onRefresh = vi.fn()
    const { result } = renderHook(() => usePullToRefresh({ scrollRef, onRefresh }))

    act(() => {
      result.current.onTouchStart(touchEvent(100))
      // 阻尼 0.45：下拉 200px → pull = 90（被上限 84 截断）
      result.current.onTouchMove(touchEvent(300))
    })
    expect(result.current.pull).toBeGreaterThan(PULL_READY_PX)

    act(() => {
      result.current.onTouchEnd()
    })
    expect(onRefresh).toHaveBeenCalledTimes(1)
    expect(result.current.pull).toBe(0)
  })

  it('下拉距离不够时不触发刷新', () => {
    const onRefresh = vi.fn()
    const { result } = renderHook(() => usePullToRefresh({ scrollRef, onRefresh }))

    act(() => {
      result.current.onTouchStart(touchEvent(100))
      result.current.onTouchMove(touchEvent(160)) // dy = 60 → pull = 27
      result.current.onTouchEnd()
    })
    expect(result.current.pull).toBe(0)
    expect(onRefresh).not.toHaveBeenCalled()
  })

  it('不在顶部时忽略手势', () => {
    const onRefresh = vi.fn()
    scrollEl.scrollTop = 40
    const { result } = renderHook(() => usePullToRefresh({ scrollRef, onRefresh }))

    act(() => {
      result.current.onTouchStart(touchEvent(100))
      result.current.onTouchMove(touchEvent(400))
    })
    expect(result.current.pull).toBe(0)
    act(() => {
      result.current.onTouchEnd()
    })
    expect(onRefresh).not.toHaveBeenCalled()
  })

  it('900ms 冷却期内不会重复触发', () => {
    const onRefresh = vi.fn()
    const { result } = renderHook(() => usePullToRefresh({ scrollRef, onRefresh }))

    const pullAndRelease = () => {
      act(() => {
        result.current.onTouchStart(touchEvent(100))
        result.current.onTouchMove(touchEvent(400))
      })
      // 松手要等一次重渲染拿到最新的 pull 值（真实使用中触摸事件之间隔着渲染帧）
      act(() => {
        result.current.onTouchEnd()
      })
    }

    pullAndRelease()
    pullAndRelease()
    expect(onRefresh).toHaveBeenCalledTimes(1)

    act(() => {
      vi.advanceTimersByTime(900)
    })
    pullAndRelease()
    expect(onRefresh).toHaveBeenCalledTimes(2)
  })
})
