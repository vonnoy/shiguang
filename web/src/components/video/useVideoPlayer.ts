// 播放器状态与交互逻辑 hook（由 VideoPlayerImpl 消费）。
//
// 本文件是对外的「门面」：外部只调用 useVideoPlayer(props)，拿到一个扁平的大对象
// （返回结构是 VideoPlayerImpl 的契约，保持不变）。
//
// 内部按关注点拆成 5 个子 Hook（都在本目录），调用顺序即依赖顺序：
//   1. useUiVisibility      控制层自动隐藏 / 唤醒计时
//   2. usePlaybackControls  播放 / 暂停、音量、静音、倍速、seek（依赖 1 的 wakeControls）
//   3. useProgressBar       进度条拖拽与悬停时间预览（依赖 2 的 seekTo）
//   4. useFullscreenPip     全屏与画中画
//   5. usePlayerGestures    根节点点击 / 双击快进 / 键盘快捷键（依赖 1/2/4）
// 本文件自己负责「加载与时间镜像」：duration / currentTime / buffered / waiting / failed、换源重置。
//
// 几个 ref 的分工（ref 不触发渲染，适合保存「随时要读、但变了不需要重画」的东西）：
//   - rootRef / videoRef / progressRef：三个 DOM 节点的引用；
//   - interactingRef / draggingRef：自动隐藏逻辑要读的「当前是否交互中 / 是否在拖进度条」；
//   - onEndedRef：父组件回调的最新值，避免 <video> 事件里拿到旧闭包。
import { useEffect, useRef, useState } from 'react'
import type { VideoPlayerProps } from './types'
import { clamp, isIOS } from './types'
import { useFullscreenPip } from './useFullscreenPip'
import { usePlaybackControls } from './usePlaybackControls'
import { usePlayerGestures } from './usePlayerGestures'
import { useProgressBar } from './useProgressBar'
import { useUiVisibility } from './useUiVisibility'

export function useVideoPlayer(props: VideoPlayerProps) {
  const {
    src,
    muted,
    paused,
    className,
    controls = true,
    keyboard = true,
    initialVolume = 1,
    defaultPlaybackRate = 1,
    onEnded,
    onPlayingChange,
  } = props
  const rootRef = useRef<HTMLDivElement>(null)
  const videoRef = useRef<HTMLVideoElement>(null)
  const progressRef = useRef<HTMLDivElement>(null)

  // 加载状态与时间镜像
  const [duration, setDuration] = useState(0)
  const [currentTime, setCurrentTime] = useState(0)
  const [buffered, setBuffered] = useState(0)
  const [waiting, setWaiting] = useState(false)
  const [failed, setFailed] = useState(false)

  // 跨子 Hook 共享的两个标志（用 ref：写它不触发渲染，读到的永远是最新值）
  const draggingRef = useRef(false)
  const interactingRef = useRef(false)
  const onEndedRef = useRef(onEnded)
  onEndedRef.current = onEnded

  // 1) 控制层显隐计时
  const { uiVisible, setUiVisible, scheduleHide, cancelHide, wakeControls } = useUiVisibility({
    videoRef,
    draggingRef,
    interactingRef,
  })

  // 2) 播放 / 暂停 / 音量 / 静音 / 倍速 / seek
  const {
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
  } = usePlaybackControls({
    videoRef,
    wakeControls,
    setCurrentTime,
    setFailed,
    src,
    paused,
    muted,
    initialVolume,
    defaultPlaybackRate,
    onPlayingChange,
  })

  // 3) 进度条拖拽与悬停预览
  const {
    dragging,
    dragTime,
    hoverTime,
    setDragTime,
    setHoverTime,
    onProgressDown,
    onProgressMove,
    finishProgress,
  } = useProgressBar({ progressRef, draggingRef, duration, seekTo, wakeControls })

  // 4) 全屏与画中画
  const { fullscreen, pipActive, toggleFullscreen, togglePip } = useFullscreenPip({
    videoRef,
    rootRef,
  })

  // 5) 画面点击 / 双击 / 键盘快捷键
  const { seekHint, setSeekHint, onRootPointerDown, onRootPointerUp, onRootKeyDown, pointerDownRef } =
    usePlayerGestures({
      rootRef,
      videoRef,
      controls,
      keyboard,
      volume,
      togglePlay,
      seekRelative,
      changeVolume,
      toggleMute,
      toggleFullscreen,
      togglePip,
      scheduleHide,
      setUiVisible,
    })

  // 播放中自动隐藏控制层；暂停时清掉计时并强制显示
  useEffect(() => {
    if (uiVisible && playing && !dragging) scheduleHide()
    if (!playing) {
      cancelHide()
      setUiVisible(true)
    }
    return () => cancelHide()
  }, [playing, dragging, uiVisible, scheduleHide, cancelHide, setUiVisible])

  // 换源时重置所有播放相关状态
  useEffect(() => {
    setFailed(false)
    setWaiting(false)
    setCurrentTime(0)
    setDuration(0)
    setBuffered(0)
    setDragTime(null)
    setHoverTime(null)
    setSeekHint(null)
    // 只在 src 变化时重置（setState 函数本身是稳定的）
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src])

  /** 从 <video>.buffered 里取最远已缓冲位置（浏览器可能给出多个不连续区间） */
  const updateBuffered = () => {
    const v = videoRef.current
    if (!v) return
    let end = 0
    for (let i = 0; i < v.buffered.length; i++) end = Math.max(end, v.buffered.end(i))
    setBuffered(end)
  }

  // ---- 以下都是给 VideoPlayerImpl 渲染用的派生值 ----
  const ios = isIOS()
  // 拖动中显示拖动位置的时间，否则显示真实播放时间
  const displayTime = dragTime ?? currentTime
  const progressRatio = duration > 0 ? clamp(displayTime / duration, 0, 1) : 0
  const bufferedRatio = duration > 0 ? clamp(buffered / duration, 0, 1) : 0
  const previewRatio =
    hoverTime !== null && duration > 0 ? clamp(hoverTime / duration, 0, 1) : null
  const hideUi = !uiVisible && playing && !dragging && controls

  const rootClass = [
    'vp',
    controls ? 'vp--interactive' : 'vp--bare',
    className ?? '',
    hideUi ? 'is-ui-hidden' : '',
    fullscreen ? 'is-fullscreen' : '',
    playing ? 'is-playing' : 'is-paused',
    waiting ? 'is-waiting' : '',
  ]
    .filter(Boolean)
    .join(' ')

  return {
    rootRef,
    videoRef,
    progressRef,
    playing,
    mutedState,
    volume,
    duration,
    currentTime,
    buffered,
    waiting,
    failed,
    rate,
    dragging,
    dragTime,
    hoverTime,
    fullscreen,
    pipActive,
    seekHint,
    togglePlay,
    cycleSpeed,
    toggleMute,
    changeVolume,
    togglePip,
    toggleFullscreen,
    wakeControls,
    scheduleHide,
    syncPlayState,
    updateBuffered,
    onProgressDown,
    onProgressMove,
    finishProgress,
    setHoverTime,
    setFailed,
    setWaiting,
    onEndedRef,
    lastVolumeRef,
    draggingRef,
    ios,
    displayTime,
    progressRatio,
    bufferedRatio,
    previewRatio,
    rootClass,
    onRootPointerDown,
    onRootPointerUp,
    onRootKeyDown,
    pointerDownRef,
    interactingRef,
    setUiVisible,
    setDuration,
    setCurrentTime,
    setMutedState,
    setVolume,
    setRate,
  }
}
