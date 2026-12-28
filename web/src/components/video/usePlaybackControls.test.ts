// @vitest-environment jsdom
import { act, renderHook } from '@testing-library/react'
import type { Dispatch, SetStateAction } from 'react'
import { beforeEach, describe, expect, it, type Mock, vi } from 'vitest'
import { usePlaybackControls } from './usePlaybackControls'

interface VideoStub {
  paused: boolean
  ended: boolean
  muted: boolean
  volume: number
  playbackRate: number
  currentTime: number
  duration: number
  play: ReturnType<typeof vi.fn>
  pause: ReturnType<typeof vi.fn>
}

function makeVideo(): VideoStub {
  return {
    paused: true,
    ended: false,
    muted: false,
    volume: 1,
    playbackRate: 1,
    currentTime: 0,
    duration: 100,
    play: vi.fn(async () => {}),
    pause: vi.fn(),
  }
}

describe('usePlaybackControls', () => {
  let video: VideoStub
  let videoRef: { current: VideoStub }
  let wakeControls: Mock<() => void>
  let setCurrentTime: Mock<Dispatch<SetStateAction<number>>>
  let setFailed: Mock<Dispatch<SetStateAction<boolean>>>

  beforeEach(() => {
    video = makeVideo()
    videoRef = { current: video }
    wakeControls = vi.fn<() => void>()
    setCurrentTime = vi.fn<Dispatch<SetStateAction<number>>>()
    setFailed = vi.fn<Dispatch<SetStateAction<boolean>>>()
  })

  function setup(extra: Partial<Parameters<typeof usePlaybackControls>[0]> = {}) {
    return renderHook(() =>
      usePlaybackControls({
        videoRef: videoRef as never,
        wakeControls,
        setCurrentTime,
        setFailed,
        src: 'a.mp4',
        ...extra,
      }),
    )
  }

  it('暂停时 togglePlay 会播放并清掉失败标记；播放中则暂停', () => {
    const { result } = setup()
    act(() => result.current.togglePlay())
    expect(video.play).toHaveBeenCalledTimes(1)
    expect(setFailed).toHaveBeenCalledWith(false)
    expect(wakeControls).toHaveBeenCalled()

    video.paused = false
    act(() => result.current.togglePlay())
    expect(video.pause).toHaveBeenCalledTimes(1)
  })

  it('seekTo 夹取到 [0, duration] 并同步当前时间镜像', () => {
    const { result } = setup()
    act(() => result.current.seekTo(200))
    expect(video.currentTime).toBe(100)
    expect(setCurrentTime).toHaveBeenCalledWith(100)

    act(() => result.current.seekTo(-5))
    expect(video.currentTime).toBe(0)
  })

  it('seekRelative 基于当前时间偏移', () => {
    video.currentTime = 30
    const { result } = setup()
    act(() => result.current.seekRelative(10))
    expect(video.currentTime).toBe(40)
  })

  it('changeVolume 夹取音量，归零时自动静音', () => {
    const { result } = setup()
    act(() => result.current.changeVolume(2))
    expect(video.volume).toBe(1)
    expect(video.muted).toBe(false)
    expect(result.current.volume).toBe(1)

    act(() => result.current.changeVolume(-1))
    expect(video.volume).toBe(0)
    expect(video.muted).toBe(true)
    expect(result.current.mutedState).toBe(true)
  })

  it('toggleMute 取消静音且音量为 0 时恢复上次音量', () => {
    const { result } = setup({ initialVolume: 0.6 })
    expect(result.current.lastVolumeRef.current).toBe(0.6)
    video.muted = true
    video.volume = 0
    act(() => result.current.toggleMute())
    expect(video.muted).toBe(false)
    expect(video.volume).toBe(0.6)
    expect(result.current.mutedState).toBe(false)
  })

  it('cycleSpeed 在倍速档位之间循环', () => {
    const { result } = setup()
    expect(result.current.rate).toBe(1)
    act(() => result.current.cycleSpeed())
    expect(result.current.rate).toBe(1.25)
    expect(video.playbackRate).toBe(1.25)
    act(() => result.current.cycleSpeed())
    act(() => result.current.cycleSpeed())
    expect(result.current.rate).toBe(2)
    act(() => result.current.cycleSpeed())
    expect(result.current.rate).toBe(1)
  })

  it('syncPlayState 同步镜像并通知外部回调', () => {
    const onPlayingChange = vi.fn()
    const { result } = setup({ onPlayingChange })
    act(() => result.current.syncPlayState(true))
    expect(result.current.playing).toBe(true)
    expect(onPlayingChange).toHaveBeenCalledWith(true)
  })

  it('syncPlayState 对相同状态去重，避免 timeupdate 兜底同步反复触发回调', () => {
    const onPlayingChange = vi.fn()
    const { result } = setup({ onPlayingChange })
    act(() => result.current.syncPlayState(true))
    act(() => result.current.syncPlayState(true))
    expect(onPlayingChange).toHaveBeenCalledTimes(1)
  })

  it('换源时重置播放状态', () => {
    const onPlayingChange = vi.fn()
    const { result, rerender } = renderHook(
      ({ src }) =>
        usePlaybackControls({
          videoRef: videoRef as never,
          wakeControls,
          setCurrentTime,
          setFailed,
          src,
          onPlayingChange,
        }),
      { initialProps: { src: 'a.mp4' } },
    )
    act(() => result.current.syncPlayState(true))
    expect(result.current.playing).toBe(true)
    rerender({ src: 'b.mp4' })
    expect(result.current.playing).toBe(false)
  })
})
