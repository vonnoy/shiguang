import { useCallback, useEffect, useRef } from 'react'
import { useNavigate } from 'react-router-dom'

/** 控制栏/顶栏自动隐藏 */
const UI_HIDE_MS = 3500
/** 多久无操作进入屏保态 */
const IDLE_MS = 60000

interface Options {
  go: (delta: number) => void
  uiVisible: boolean
  idle: boolean
  setUiVisible: (v: boolean) => void
  setIdle: (v: boolean) => void
  setPaused: (fn: (p: boolean) => boolean) => void
  setMuted: (fn: (m: boolean) => boolean) => void
  setSource: (s: string) => void
}

/** 电视模式输入处理：遥控器/键盘焦点导航、触摸滑动、自动隐藏控制栏与全屏切换。 */
export function useTvInput({
  go,
  uiVisible,
  idle,
  setUiVisible,
  setIdle,
  setPaused,
  setMuted,
  setSource,
}: Options) {
  const navigate = useNavigate()
  const hideTimer = useRef<number | undefined>(undefined)
  const idleTimer = useRef<number | undefined>(undefined)

  const showUi = useCallback(() => {
    setUiVisible(true)
    setIdle(false)
    if (hideTimer.current) window.clearTimeout(hideTimer.current)
    if (idleTimer.current) window.clearTimeout(idleTimer.current)
    hideTimer.current = window.setTimeout(() => {
      const active = document.activeElement as HTMLElement | null
      if (active?.closest('.tv__controls')) active.blur()
      setUiVisible(false)
    }, UI_HIDE_MS)
    idleTimer.current = window.setTimeout(() => {
      setIdle(true)
      setUiVisible(false)
    }, IDLE_MS)
  }, [setIdle, setUiVisible])

  useEffect(() => {
    showUi()
    return () => {
      if (hideTimer.current) window.clearTimeout(hideTimer.current)
      if (idleTimer.current) window.clearTimeout(idleTimer.current)
    }
  }, [showUi])

  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {})
    } else {
      void document.documentElement.requestFullscreen?.().catch(() => {})
    }
  }, [])

  // 遥控器 / 键盘
  useEffect(() => {
    const controlButtons = () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>('.tv__controls button'))
    // 电视遥控器方向键：在控制栏按钮之间按空间位置移动焦点
    const moveFocus = (dir: 'left' | 'right' | 'up' | 'down') => {
      const buttons = controlButtons()
      if (buttons.length === 0) return
      const active = document.activeElement as HTMLButtonElement | null
      if (!active || !buttons.includes(active)) {
        buttons[0]?.focus()
        return
      }
      const ar = active.getBoundingClientRect()
      const acx = ar.left + ar.width / 2
      const acy = ar.top + ar.height / 2
      let best: HTMLButtonElement | null = null
      let bestScore = Infinity
      for (const b of buttons) {
        if (b === active) continue
        const r = b.getBoundingClientRect()
        const dx = r.left + r.width / 2 - acx
        const dy = r.top + r.height / 2 - acy
        const ok =
          dir === 'left' ? dx < -4 : dir === 'right' ? dx > 4 : dir === 'up' ? dy < -4 : dy > 4
        if (!ok) continue
        const primary = dir === 'left' || dir === 'right' ? Math.abs(dx) : Math.abs(dy)
        const secondary = dir === 'left' || dir === 'right' ? Math.abs(dy) : Math.abs(dx)
        const score = primary + secondary * 2
        if (score < bestScore) {
          bestScore = score
          best = b
        }
      }
      if (best) best.focus()
    }
    const onKey = (e: KeyboardEvent) => {
      const active = document.activeElement as HTMLElement | null
      const inControls = !!active?.closest('.tv__controls')
      if (inControls) {
        // 焦点在控制栏上：方向键移动焦点，Enter/空格交给按钮自身触发
        if (
          e.key === 'ArrowLeft' ||
          e.key === 'ArrowRight' ||
          e.key === 'ArrowUp' ||
          e.key === 'ArrowDown'
        ) {
          e.preventDefault()
          showUi()
          moveFocus(
            e.key === 'ArrowLeft'
              ? 'left'
              : e.key === 'ArrowRight'
                ? 'right'
                : e.key === 'ArrowUp'
                  ? 'up'
                  : 'down',
          )
          return
        }
        if (e.key === 'Enter' || e.key === ' ') {
          showUi()
          return
        }
        if (e.key === 'Escape') {
          active?.blur()
          showUi()
          return
        }
      }
      if (e.key === 'ArrowDown' && uiVisible && !idle) {
        // 遥控器向下唤出并聚焦控制栏
        e.preventDefault()
        showUi()
        window.setTimeout(() => moveFocus('down'), 0)
        return
      }
      if (e.key === 'ArrowUp' && uiVisible && !idle) {
        e.preventDefault()
        showUi()
        window.setTimeout(() => moveFocus('up'), 0)
        return
      }
      if (e.key === 'Enter') {
        e.preventDefault()
        if (!uiVisible || idle) {
          showUi()
        } else {
          setUiVisible(false)
        }
        return
      }
      showUi()
      switch (e.key) {
        case 'ArrowRight':
          e.preventDefault()
          go(1)
          break
        case 'ArrowLeft':
          e.preventDefault()
          go(-1)
          break
        case ' ':
          e.preventDefault()
          setPaused((p) => !p)
          break
        case '1':
          setSource('auto')
          break
        case '2':
          setSource('on_this_day')
          break
        case '3':
          setSource('featured')
          break
        case '4':
          setSource('collections')
          break
        case 'm':
        case 'M':
          setMuted((m) => !m)
          break
        case 'f':
        case 'F':
          toggleFullscreen()
          break
        case 'Escape':
          if (document.fullscreenElement) {
            void document.exitFullscreen().catch(() => {})
          } else {
            navigate('/')
          }
          break
        default:
          break
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [
    go,
    showUi,
    toggleFullscreen,
    navigate,
    uiVisible,
    idle,
    setPaused,
    setMuted,
    setSource,
    setUiVisible,
  ])

  // 触摸左右滑动切换；轻点画面（不含控制栏）切换播放/暂停
  const pointerRef = useRef<{ x: number; y: number; t: number; touch: boolean } | null>(null)
  const onPointerDown = (e: React.PointerEvent) => {
    showUi()
    const target = e.target as HTMLElement | null
    if (target?.closest('.tv__controls, button, a, input, select, textarea')) {
      pointerRef.current = null
      return
    }
    pointerRef.current = {
      x: e.clientX,
      y: e.clientY,
      t: performance.now(),
      touch: e.pointerType !== 'mouse',
    }
  }
  const onPointerUp = (e: React.PointerEvent) => {
    const s = pointerRef.current
    pointerRef.current = null
    if (!s) return
    const dx = e.clientX - s.x
    const dy = e.clientY - s.y
    if (s.touch && Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.4) {
      go(dx < 0 ? 1 : -1)
      return
    }
    if (Math.abs(dx) < 12 && Math.abs(dy) < 12 && performance.now() - s.t < 500) {
      setPaused((p) => !p)
      showUi()
    }
  }

  return {
    showUi,
    toggleFullscreen,
    onPointerDown,
    onPointerUp,
    onPointerCancel: () => {
      pointerRef.current = null
    },
  }
}
