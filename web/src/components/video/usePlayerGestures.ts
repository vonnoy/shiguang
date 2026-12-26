// 播放器画面上的手势与键盘：
//   - 鼠标：单击画面播放 / 暂停，双击进全屏；
//   - 触屏：单击显示 / 隐藏控制层；双击左侧快退 10 秒、中间播放 / 暂停、右侧快进 10 秒；
//   - 键盘：空格/K 播放暂停、←/→ 快退快进 5 秒、↑/↓ 调音量、M 静音、F 全屏、P 画中画。
//
// 单击和双击要区分：第一次点下后先等 280ms，若期间来了第二次点击就按双击处理，
// 并取消第一次的单击计时器（tapRef.timer）。
import {
  type Dispatch,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
  type SetStateAction,
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import { DOUBLE_TAP_MS, DOUBLE_TAP_SEEK, SEEK_STEP } from './types'

interface UsePlayerGesturesOptions {
  rootRef: RefObject<HTMLDivElement | null>
  videoRef: RefObject<HTMLVideoElement | null>
  /** 是否启用控制层（false = 外部自带控制条的轮播场景，不响应手势） */
  controls: boolean
  /** 是否启用键盘快捷键 */
  keyboard: boolean
  /** 当前音量镜像（键盘 ↑/↓ 在拿不到 video 元素时作为兜底值） */
  volume: number
  togglePlay: () => void
  seekRelative: (delta: number) => void
  changeVolume: (value: number) => void
  toggleMute: () => void
  toggleFullscreen: () => void
  togglePip: () => Promise<void>
  scheduleHide: (delay?: number) => void
  setUiVisible: Dispatch<SetStateAction<boolean>>
}

interface TapRecord {
  x: number
  y: number
  t: number
  timer?: number
}

export function usePlayerGestures({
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
}: UsePlayerGesturesOptions) {
  // 双击快进/快退时屏幕中央的小提示（key 变化让同方向连续触发也能重新播放动画）
  const [seekHint, setSeekHint] = useState<{ dir: 'back' | 'forward'; key: number } | null>(null)
  const hintTimerRef = useRef<number | undefined>(undefined)
  // 单击等待双击的计时器（tapRef.timer）与上一次轻点的位置 / 时间
  const tapRef = useRef<TapRecord | null>(null)
  const lastTapRef = useRef<{ x: number; y: number; t: number } | null>(null)
  // pointerdown 时记录起点，pointerup 时用它判断「是点击还是拖动 / 长按」
  const pointerDownRef = useRef<{ x: number; y: number; t: number } | null>(null)

  const showSeekHint = useCallback((dir: 'back' | 'forward') => {
    setSeekHint({ dir, key: Date.now() })
    if (hintTimerRef.current !== undefined) window.clearTimeout(hintTimerRef.current)
    hintTimerRef.current = window.setTimeout(() => setSeekHint(null), 650)
  }, [])

  // 卸载时清理计时器
  useEffect(
    () => () => {
      if (hintTimerRef.current !== undefined) window.clearTimeout(hintTimerRef.current)
      if (tapRef.current?.timer !== undefined) window.clearTimeout(tapRef.current.timer)
    },
    [],
  )

  /** 点击落在控制层 / 按钮 / 输入框上时不算「点画面」 */
  const isInteractiveTarget = (target: EventTarget | null) =>
    (target as HTMLElement | null)?.closest('.vp__controls, button, input, a, select, textarea') !=
    null

  const onRootPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!controls) return
    e.stopPropagation()
    if (isInteractiveTarget(e.target)) return
    // 鼠标点击画面时把焦点移到播放器根节点，键盘快捷键才能立刻生效
    if (e.pointerType === 'mouse') rootRef.current?.focus({ preventScroll: true })
    pointerDownRef.current = { x: e.clientX, y: e.clientY, t: performance.now() }
  }

  const onRootPointerUp = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!controls) return
    e.stopPropagation()
    if (isInteractiveTarget(e.target)) return
    const down = pointerDownRef.current
    pointerDownRef.current = null
    if (!down) return
    const dx = e.clientX - down.x
    const dy = e.clientY - down.y
    const dt = performance.now() - down.t
    // 位移超过 10px 或按住超过 450ms：是拖动 / 长按，不算点击
    if (Math.abs(dx) > 10 || Math.abs(dy) > 10 || dt > 450) return

    if (e.pointerType === 'mouse') {
      togglePlay()
      return
    }

    // 触摸：单指轻点显示/隐藏控制层；双击左右快退/快进 10 秒，双击中间播放/暂停
    const now = performance.now()
    const last = lastTapRef.current
    const isDouble =
      last !== null &&
      now - last.t < DOUBLE_TAP_MS &&
      Math.hypot(e.clientX - last.x, e.clientY - last.y) < 48
    if (isDouble) {
      if (tapRef.current?.timer !== undefined) window.clearTimeout(tapRef.current.timer)
      tapRef.current = null
      lastTapRef.current = null
      // 按点击位置在画面宽度上的比例分区：左 35% 快退、右 35% 快进、中间播放/暂停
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

  const onRootKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (!keyboard) return
    const target = e.target as HTMLElement | null
    const inInput = target?.closest('input, textarea, select')
    const inButton = target?.closest('button, a')
    const key = e.key
    // 键盘事件统一 preventDefault + stopPropagation，避免空格滚动页面或触发页面级快捷键
    const handle = (fn: () => void) => {
      e.preventDefault()
      e.stopPropagation()
      fn()
    }
    if (key === ' ' || key === 'k' || key === 'K') {
      if (inInput) return
      // 空格落在按钮上要让按钮自己响应（无障碍常规行为）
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

  return {
    seekHint,
    setSeekHint,
    onRootPointerDown,
    onRootPointerUp,
    onRootKeyDown,
    pointerDownRef,
  }
}
