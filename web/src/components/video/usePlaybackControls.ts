// 播放控制：播放 / 暂停、跳转、音量 / 静音、倍速，以及受控 props 与 <video> 元素的同步。
//
// 真实播放由原生 <video> 元素负责（videoRef.current）；这里的 state 只是「镜像」，
// 用来驱动 React 渲染控制条（比如按钮图标、进度时间）。所以每个动作都是：
//   先改原生元素 → 再 setState 同步镜像。
import {
  type Dispatch,
  type RefObject,
  type SetStateAction,
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import { clamp, SPEEDS } from './types'

interface UsePlaybackControlsOptions {
  videoRef: RefObject<HTMLVideoElement | null>
  /** 显示控制层并重置自动隐藏计时（来自 useUiVisibility） */
  wakeControls: () => void
  /** 当前时间镜像的 setter（由 useVideoPlayer 持有，seek 时同步） */
  setCurrentTime: Dispatch<SetStateAction<number>>
  /** 加载失败标记的 setter（用户重新点播放时清掉错误态） */
  setFailed: Dispatch<SetStateAction<boolean>>
  src: string
  /** 受控暂停；不传则由播放器内部控制 */
  paused?: boolean
  /** 受控静音；不传则由播放器内部控制 */
  muted?: boolean
  initialVolume?: number
  defaultPlaybackRate?: number
  onPlayingChange?: (playing: boolean) => void
}

export function usePlaybackControls({
  videoRef,
  wakeControls,
  setCurrentTime,
  setFailed,
  src,
  paused,
  muted,
  initialVolume = 1,
  defaultPlaybackRate = 1,
  onPlayingChange,
}: UsePlaybackControlsOptions) {
  const [playing, setPlaying] = useState(false)
  const [mutedState, setMutedState] = useState(Boolean(muted))
  const [volume, setVolume] = useState(() => clamp(initialVolume, 0, 1))
  const [rate, setRate] = useState(defaultPlaybackRate)

  // 静音前的音量：取消静音时如果音量是 0，恢复到上次的值
  const lastVolumeRef = useRef(initialVolume > 0 ? initialVolume : 1)
  // 「是否在播放」镜像的最新值：用于去重（play/playing/timeupdate 可能连续触发同一状态）
  const playingRef = useRef(false)
  // 回调放进 ref：即使父组件每次渲染都传新函数，effect / 事件里读到的也是最新的
  const onPlayingChangeRef = useRef(onPlayingChange)
  onPlayingChangeRef.current = onPlayingChange

  /**
   * 同步「是否在播放」镜像并通知外部回调（由 <video> 的 onPlay / onPlaying / onPause / onEnded / onError 调用）。
   * 相同值重复调用会直接忽略，避免 timeupdate 兜底同步时反复触发父组件回调。
   */
  const syncPlayState = useCallback((value: boolean) => {
    if (playingRef.current === value) return
    playingRef.current = value
    setPlaying(value)
    onPlayingChangeRef.current?.(value)
  }, [])

  const togglePlay = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    if (v.paused || v.ended) {
      setFailed(false)
      void v.play().catch(() => {})
    } else {
      v.pause()
    }
    wakeControls()
  }, [videoRef, wakeControls, setFailed])

  /** 跳到指定秒数（超出范围自动夹到 [0, duration]） */
  const seekTo = useCallback(
    (time: number) => {
      const v = videoRef.current
      if (!v) return
      const max = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : time
      v.currentTime = clamp(time, 0, max)
      setCurrentTime(v.currentTime)
    },
    [videoRef, setCurrentTime],
  )

  /** 相对当前进度快进 / 快退（键盘方向键、双击左右屏） */
  const seekRelative = useCallback(
    (delta: number) => {
      const v = videoRef.current
      if (!v) return
      seekTo(v.currentTime + delta)
      wakeControls()
    },
    [videoRef, seekTo, wakeControls],
  )

  const toggleMute = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    const next = !v.muted
    v.muted = next
    if (!next && v.volume === 0) v.volume = lastVolumeRef.current
    setMutedState(next)
    wakeControls()
  }, [videoRef, wakeControls])

  const changeVolume = useCallback(
    (value: number) => {
      const v = videoRef.current
      if (!v) return
      const next = clamp(value, 0, 1)
      v.volume = next
      v.muted = next === 0
      if (next > 0) lastVolumeRef.current = next
      setVolume(next)
      setMutedState(next === 0)
      wakeControls()
    },
    [videoRef, wakeControls],
  )

  /** 在 SPEEDS 里循环切换倍速（1× → 1.25× → 1.5× → 2× → 1×） */
  const cycleSpeed = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    const idx = SPEEDS.indexOf(rate)
    const next = SPEEDS[(idx + 1) % SPEEDS.length] ?? 1
    setRate(next)
    v.playbackRate = next
    wakeControls()
  }, [videoRef, rate, wakeControls])

  // 受控 paused / muted：父组件改这两个 prop 时，同步到原生 <video>
  useEffect(() => {
    const v = videoRef.current
    if (!v || paused === undefined) return
    if (paused) v.pause()
    else void v.play().catch(() => {})
  }, [paused, videoRef])

  useEffect(() => {
    const v = videoRef.current
    if (!v || muted === undefined) return
    v.muted = muted
    setMutedState(muted)
  }, [muted, videoRef])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.playbackRate = rate
  }, [rate, videoRef])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.volume = clamp(initialVolume, 0, 1)
    // 仅在挂载/换源时应用初始音量
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src])

  // 换源时重置播放镜像（新视频开始时由 play/playing/timeupdate 事件重新同步）
  useEffect(() => {
    playingRef.current = false
    setPlaying(false)
  }, [src])

  return {
    playing,
    mutedState,
    volume,
    rate,
    lastVolumeRef,
    togglePlay,
    seekTo,
    seekRelative,
    toggleMute,
    changeVolume,
    cycleSpeed,
    syncPlayState,
    setMutedState,
    setVolume,
    setRate,
  }
}
