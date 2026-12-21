// 播放器状态与交互逻辑 hook（由 VideoPlayerImpl 消费）。
import { useCallback, useEffect, useRef, useState } from 'react'
import { enterVideoFullscreen } from '../../fullscreen'
import type { VideoPlayerProps } from './types'
import {
  PIP_SUPPORTED,
  SPEEDS,
  HIDE_DELAY_MS,
  DOUBLE_TAP_MS,
  SEEK_STEP,
  DOUBLE_TAP_SEEK,
  clamp,
  isIOS,
} from './types'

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

  const [playing, setPlaying] = useState(false)
  const [mutedState, setMutedState] = useState(Boolean(muted))
  const [volume, setVolume] = useState(() => clamp(initialVolume, 0, 1))
  const [duration, setDuration] = useState(0)
  const [currentTime, setCurrentTime] = useState(0)
  const [buffered, setBuffered] = useState(0)
  const [waiting, setWaiting] = useState(false)
  const [failed, setFailed] = useState(false)
  const [rate, setRate] = useState(defaultPlaybackRate)
  const [dragging, setDragging] = useState(false)
  const [dragTime, setDragTime] = useState<number | null>(null)
  const [hoverTime, setHoverTime] = useState<number | null>(null)
  const [uiVisible, setUiVisible] = useState(true)
  const [fullscreen, setFullscreen] = useState(false)
  const [pipActive, setPipActive] = useState(false)
  const [seekHint, setSeekHint] = useState<{ dir: 'back' | 'forward'; key: number } | null>(null)

  const lastVolumeRef = useRef(initialVolume > 0 ? initialVolume : 1)
  const hideTimerRef = useRef<number | undefined>(undefined)
  const hintTimerRef = useRef<number | undefined>(undefined)
  const interactingRef = useRef(false)
  const draggingRef = useRef(false)
  const tapRef = useRef<{ x: number; y: number; t: number; timer?: number } | null>(null)
  const lastTapRef = useRef<{ x: number; y: number; t: number } | null>(null)
  const pointerDownRef = useRef<{ x: number; y: number; t: number } | null>(null)

  const onEndedRef = useRef(onEnded)
  const onPlayingChangeRef = useRef(onPlayingChange)
  onEndedRef.current = onEnded
  onPlayingChangeRef.current = onPlayingChange

  const showSeekHint = useCallback((dir: 'back' | 'forward') => {
    setSeekHint({ dir, key: Date.now() })
    if (hintTimerRef.current !== undefined) window.clearTimeout(hintTimerRef.current)
    hintTimerRef.current = window.setTimeout(() => setSeekHint(null), 650)
  }, [])

  const scheduleHide = useCallback((delay = HIDE_DELAY_MS) => {
    if (hideTimerRef.current !== undefined) window.clearTimeout(hideTimerRef.current)
    hideTimerRef.current = window.setTimeout(() => {
      const v = videoRef.current
      if (v && !v.paused && !v.ended && !interactingRef.current && !draggingRef.current) {
        setUiVisible(false)
      }
    }, delay)
  }, [])

  const wakeControls = useCallback(() => {
    setUiVisible(true)
    if (!interactingRef.current) scheduleHide()
  }, [scheduleHide])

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
  }, [wakeControls])

  const seekTo = useCallback(
    (time: number) => {
      const v = videoRef.current
      if (!v) return
      const max = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : time
      v.currentTime = clamp(time, 0, max)
      setCurrentTime(v.currentTime)
    },
    [],
  )

  const seekRelative = useCallback(
    (delta: number) => {
      const v = videoRef.current
      if (!v) return
      seekTo(v.currentTime + delta)
      wakeControls()
    },
    [seekTo, wakeControls],
  )

  const toggleMute = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    const next = !v.muted
    v.muted = next
    if (!next && v.volume === 0) v.volume = lastVolumeRef.current
    setMutedState(next)
    wakeControls()
  }, [wakeControls])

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
    [wakeControls],
  )

  const cycleSpeed = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    const idx = SPEEDS.indexOf(rate)
    const next = SPEEDS[(idx + 1) % SPEEDS.length] ?? 1
    setRate(next)
    v.playbackRate = next
    wakeControls()
  }, [rate, wakeControls])

  const toggleFullscreen = useCallback(() => {
    const v = videoRef.current
    const root = rootRef.current
    if (!v) return
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {})
      return
    }
    void enterVideoFullscreen(v, root)
  }, [])

  const togglePip = useCallback(async () => {
    const v = videoRef.current
    if (!v || !PIP_SUPPORTED) return
    try {
      if (document.pictureInPictureElement) await document.exitPictureInPicture()
      else await v.requestPictureInPicture()
    } catch {
      // 浏览器拒绝时忽略
    }
  }, [])

  // 受控 paused / muted 与倍速、音量同步
  useEffect(() => {
    const v = videoRef.current
    if (!v || paused === undefined) return
    if (paused) v.pause()
    else void v.play().catch(() => {})
  }, [paused])

  useEffect(() => {
    const v = videoRef.current
    if (!v || muted === undefined) return
    v.muted = muted
    setMutedState(muted)
  }, [muted])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.playbackRate = rate
  }, [rate])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.volume = clamp(initialVolume, 0, 1)
    // 仅在挂载/换源时应用初始音量
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src])

  // src 变化时重置播放状态
  useEffect(() => {
    setFailed(false)
    setWaiting(false)
    setCurrentTime(0)
    setDuration(0)
    setBuffered(0)
    setDragTime(null)
    setHoverTime(null)
    setSeekHint(null)
  }, [src])

  useEffect(() => {
    if (uiVisible && playing && !dragging) scheduleHide()
    if (!playing) {
      if (hideTimerRef.current !== undefined) window.clearTimeout(hideTimerRef.current)
      setUiVisible(true)
    }
    return () => {
      if (hideTimerRef.current !== undefined) window.clearTimeout(hideTimerRef.current)
    }
  }, [playing, dragging, uiVisible, scheduleHide])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    const onEnter = () => setPipActive(true)
    const onLeave = () => setPipActive(false)
    v.addEventListener('enterpictureinpicture', onEnter)
    v.addEventListener('leavepictureinpicture', onLeave)
    return () => {
      v.removeEventListener('enterpictureinpicture', onEnter)
      v.removeEventListener('leavepictureinpicture', onLeave)
    }
  }, [])

  useEffect(() => {
    const onFs = () => setFullscreen(document.fullscreenElement === rootRef.current)
    document.addEventListener('fullscreenchange', onFs)
    return () => {
      document.removeEventListener('fullscreenchange', onFs)
      if (hideTimerRef.current !== undefined) window.clearTimeout(hideTimerRef.current)
      if (hintTimerRef.current !== undefined) window.clearTimeout(hintTimerRef.current)
      if (tapRef.current?.timer !== undefined) window.clearTimeout(tapRef.current.timer)
    }
  }, [])

  const updateBuffered = () => {
    const v = videoRef.current
    if (!v) return
    let end = 0
    for (let i = 0; i < v.buffered.length; i++) end = Math.max(end, v.buffered.end(i))
    setBuffered(end)
  }

  const syncPlayState = (value: boolean) => {
    setPlaying(value)
    onPlayingChangeRef.current?.(value)
  }

  // 进度条：点击/拖动 seek，悬停显示时间预览
  const timeFromPointer = (clientX: number): number => {
    const el = progressRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    if (rect.width <= 0 || duration <= 0) return 0
    return clamp(((clientX - rect.left) / rect.width) * duration, 0, duration)
  }

  const onProgressDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (duration <= 0) return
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

  const onProgressMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (duration <= 0) return
    const t = timeFromPointer(e.clientX)
    if (draggingRef.current) {
      setDragTime(t)
      setHoverTime(t)
    } else {
      setHoverTime(t)
    }
  }

  const finishProgress = (e: React.PointerEvent<HTMLDivElement>, commit: boolean) => {
    if (!draggingRef.current) return
    const t = timeFromPointer(e.clientX)
    draggingRef.current = false
    setDragging(false)
    if (commit) {
      seekTo(t)
      wakeControls()
    }
    setDragTime(null)
    if (e.pointerType !== 'mouse') setHoverTime(null)
  }

  const onRootPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!controls) return
    e.stopPropagation()
    const target = e.target as HTMLElement | null
    if (target?.closest('.vp__controls, button, input, a, select, textarea')) return
    if (e.pointerType === 'mouse') rootRef.current?.focus({ preventScroll: true })
    pointerDownRef.current = { x: e.clientX, y: e.clientY, t: performance.now() }
  }

  const onRootPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!controls) return
    e.stopPropagation()
    const target = e.target as HTMLElement | null
    if (target?.closest('.vp__controls, button, input, a, select, textarea')) return
    const down = pointerDownRef.current
    pointerDownRef.current = null
    if (!down) return
    const dx = e.clientX - down.x
    const dy = e.clientY - down.y
    const dt = performance.now() - down.t
    if (Math.abs(dx) > 10 || Math.abs(dy) > 10 || dt > 450) return

    if (e.pointerType === 'mouse') {
      togglePlay()
      return
    }

    // 触摸：单指轻点显示/隐藏控制层；双击左右快退/快进 10 秒，双击中间播放/暂停
    const now = performance.now()
    const last = lastTapRef.current
    const isDouble =
      last !== null && now - last.t < DOUBLE_TAP_MS && Math.hypot(e.clientX - last.x, e.clientY - last.y) < 48
    if (isDouble) {
      if (tapRef.current?.timer !== undefined) window.clearTimeout(tapRef.current.timer)
      tapRef.current = null
      lastTapRef.current = null
      const root = rootRef.current
      const rect = root?.getBoundingClientRect()
      const ratio = rect && rect.width > 0 ? (e.clientX - rect.left) / rect.width : 0.5
      if (ratio < 0.35) {
        seekRelative(-DOUBLE_TAP_SEEK)
        showSeekHint('back')
      } else if (ratio > 0.65) {
        seekRelative(DOUBLE_TAP_SEEK)
        showSeekHint('forward')
      } else {
        togglePlay()
      }
      return
    }
    lastTapRef.current = { x: e.clientX, y: e.clientY, t: now }
    if (tapRef.current?.timer !== undefined) window.clearTimeout(tapRef.current.timer)
    tapRef.current = {
      x: e.clientX,
      y: e.clientY,
      t: now,
      timer: window.setTimeout(() => {
        tapRef.current = null
        lastTapRef.current = null
        setUiVisible((visible) => {
          const next = !visible
          if (next) scheduleHide()
          return next
        })
      }, 280),
    }
  }

  const onRootKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!keyboard) return
    const target = e.target as HTMLElement | null
    const inInput = target?.closest('input, textarea, select')
    const inButton = target?.closest('button, a')
    const key = e.key
    const handle = (fn: () => void) => {
      e.preventDefault()
      e.stopPropagation()
      fn()
    }
    if (key === ' ' || key === 'k' || key === 'K') {
      if (inInput) return
      if (key === ' ' && inButton) return
      handle(togglePlay)
    } else if (key === 'ArrowLeft') {
      if (inInput) return
      handle(() => seekRelative(-SEEK_STEP))
    } else if (key === 'ArrowRight') {
      if (inInput) return
      handle(() => seekRelative(SEEK_STEP))
    } else if (key === 'ArrowUp') {
      if (inInput) return
      handle(() => changeVolume((videoRef.current?.volume ?? volume) + 0.1))
    } else if (key === 'ArrowDown') {
      if (inInput) return
      handle(() => changeVolume((videoRef.current?.volume ?? volume) - 0.1))
    } else if (key === 'm' || key === 'M') {
      if (inInput) return
      handle(toggleMute)
    } else if (key === 'f' || key === 'F') {
      handle(toggleFullscreen)
    } else if (key === 'p' || key === 'P') {
      if (inInput) return
      handle(() => void togglePip())
    }
  }

  const ios = isIOS()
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
