// @vitest-environment jsdom
import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { HIDE_DELAY_MS } from './types'
import { useUiVisibility } from './useUiVisibility'

function fakeVideo(paused: boolean): HTMLVideoElement {
  return { paused, ended: false } as unknown as HTMLVideoElement
}

describe('useUiVisibility', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  function setup(paused = false) {
    const videoRef = { current: fakeVideo(paused) }
    const draggingRef = { current: false }
    const interactingRef = { current: false }
    const hook = renderHook(() => useUiVisibility({ videoRef, draggingRef, interactingRef }))
    return { ...hook, videoRef, draggingRef, interactingRef }
  }

  it('播放中到时间后自动隐藏控制层', () => {
    const { result } = setup()
    expect(result.current.uiVisible).toBe(true)
    act(() => {
      result.current.scheduleHide()
    })
    act(() => {
      vi.advanceTimersByTime(HIDE_DELAY_MS)
    })
    expect(result.current.uiVisible).toBe(false)
  })

  it('视频暂停时不隐藏', () => {
    const { result } = setup(true)
    act(() => {
      result.current.scheduleHide()
      vi.advanceTimersByTime(HIDE_DELAY_MS)
    })
    expect(result.current.uiVisible).toBe(true)
  })

  it('正在拖进度条或悬停交互时不隐藏', () => {
    const dragging = setup()
    dragging.draggingRef.current = true
    act(() => {
      dragging.result.current.scheduleHide()
      vi.advanceTimersByTime(HIDE_DELAY_MS)
    })
    expect(dragging.result.current.uiVisible).toBe(true)

    const hovering = setup()
    hovering.interactingRef.current = true
    act(() => {
      hovering.result.current.scheduleHide()
      vi.advanceTimersByTime(HIDE_DELAY_MS)
    })
    expect(hovering.result.current.uiVisible).toBe(true)
    // 悬停中 wakeControls 不应启动隐藏计时
    act(() => {
      hovering.result.current.wakeControls()
      vi.advanceTimersByTime(HIDE_DELAY_MS)
    })
    expect(hovering.result.current.uiVisible).toBe(true)
  })

  it('wakeControls 重新显示并重新计时，连续调用重置计时器', () => {
    const { result } = setup()
    act(() => {
      result.current.scheduleHide()
      vi.advanceTimersByTime(HIDE_DELAY_MS - 10)
      result.current.scheduleHide()
      vi.advanceTimersByTime(HIDE_DELAY_MS - 10)
    })
    // 第一次计时被重置，此时还没到第二次的截止时间
    expect(result.current.uiVisible).toBe(true)
    act(() => {
      vi.advanceTimersByTime(20)
    })
    expect(result.current.uiVisible).toBe(false)

    act(() => result.current.wakeControls())
    expect(result.current.uiVisible).toBe(true)
  })
})
