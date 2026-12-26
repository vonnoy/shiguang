import { useEffect, useRef, useState } from 'react'
import type { MediaItem } from '../../api/types'

const ZOOM_SCALE = 2.5

interface Options {
  photoInteractive: boolean
  /** 视频详情：允许在视频区域左右滑动切换，轻点仍交给播放器控制层 */
  videoInteractive?: boolean
  prev: MediaItem | null
  next: MediaItem | null
  goTo: (item: MediaItem | null | undefined) => void
}

/**
 * 媒体详情页照片手势与缩放状态：
 * - 双击/点击以点击点为中心放大，放大后拖动平移
 * - 未放大时左右拖动切换上一张/下一张（首尾橡皮筋阻力），视频同样支持左右滑动切换
 * - 轻点照片切换沉浸模式；视频轻点留给播放器控制层
 */
export function usePhotoGestures({
  photoInteractive,
  videoInteractive = false,
  prev,
  next,
  goTo,
}: Options) {
  const [immersive, setImmersive] = useState(false)
  const [dragX, setDragX] = useState(0)
  const [dragging, setDragging] = useState(false)
  const [zoom, setZoom] = useState(1)
  const [pan, setPan] = useState({ x: 0, y: 0 })
  const [panning, setPanning] = useState(false)
  const zoomBoxRef = useRef<HTMLDivElement>(null)
  const zoomBaseRef = useRef<{ w: number; h: number } | null>(null)
  const lastTapRef = useRef<{ x: number; y: number; t: number } | null>(null)
  const singleTapTimerRef = useRef<number | null>(null)
  const prevRef = useRef<MediaItem | null>(null)
  const nextRef = useRef<MediaItem | null>(null)
  prevRef.current = prev
  nextRef.current = next

  useEffect(() => {
    return () => {
      if (singleTapTimerRef.current !== null) window.clearTimeout(singleTapTimerRef.current)
    }
  }, [])

  const resetGestures = () => {
    setDragX(0)
    setDragging(false)
    setZoom(1)
    setPan({ x: 0, y: 0 })
    setPanning(false)
    zoomBaseRef.current = null
    lastTapRef.current = null
    if (singleTapTimerRef.current !== null) {
      window.clearTimeout(singleTapTimerRef.current)
      singleTapTimerRef.current = null
    }
  }

  const resetZoom = () => {
    setZoom(1)
    setPan({ x: 0, y: 0 })
    setPanning(false)
    zoomBaseRef.current = null
  }

  const zoomToPoint = (clientX: number, clientY: number) => {
    const box = zoomBoxRef.current
    if (!box) return
    const rect = box.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return
    const base = { w: rect.width, h: rect.height }
    zoomBaseRef.current = base
    const cx = rect.left + rect.width / 2
    const cy = rect.top + rect.height / 2
    const maxX = (base.w * (ZOOM_SCALE - 1)) / 2
    const maxY = (base.h * (ZOOM_SCALE - 1)) / 2
    const tx = Math.max(-maxX, Math.min(maxX, (clientX - cx) * (ZOOM_SCALE - 1)))
    const ty = Math.max(-maxY, Math.min(maxY, (clientY - cy) * (ZOOM_SCALE - 1)))
    setZoom(ZOOM_SCALE)
    setPan({ x: tx, y: ty })
  }

  const clampPan = (x: number, y: number, scale: number) => {
    const base = zoomBaseRef.current
    if (!base) return { x, y }
    const maxX = (base.w * (scale - 1)) / 2
    const maxY = (base.h * (scale - 1)) / 2
    return {
      x: Math.max(-maxX, Math.min(maxX, x)),
      y: Math.max(-maxY, Math.min(maxY, y)),
    }
  }

  // 手机：单指轻点（延迟 280ms 等待双击）切换沉浸；双击切换放大/还原
  const handlePhotoTap = (x: number, y: number) => {
    const now = performance.now()
    const last = lastTapRef.current
    if (last && now - last.t < 320 && Math.hypot(x - last.x, y - last.y) < 36) {
      lastTapRef.current = null
      if (singleTapTimerRef.current !== null) {
        window.clearTimeout(singleTapTimerRef.current)
        singleTapTimerRef.current = null
      }
      if (zoom > 1) resetZoom()
      else zoomToPoint(x, y)
      return
    }
    lastTapRef.current = { x, y, t: now }
    if (singleTapTimerRef.current !== null) window.clearTimeout(singleTapTimerRef.current)
    singleTapTimerRef.current = window.setTimeout(() => {
      singleTapTimerRef.current = null
      lastTapRef.current = null
      setImmersive((v) => !v)
    }, 280)
  }

  const swipeRef = useRef<{
    id: number
    x: number
    y: number
    t: number
    decided: boolean
    horizontal: boolean
  } | null>(null)
  const panSessionRef = useRef<{
    pointerId: number
    x: number
    y: number
    lastX: number
    lastY: number
    moved: boolean
    mouse: boolean
  } | null>(null)

  const onPointerDown = (e: React.PointerEvent) => {
    const target = e.target as HTMLElement | null
    if (
      target?.closest(
        '.vp__controls, button, a, input, select, textarea, .sheet-panel, .sheet-mask',
      )
    )
      return
    const onVideo = !!target?.closest('video')
    if (onVideo && !photoInteractive && !videoInteractive) return
    if (videoInteractive && !target?.closest('.viewer__stage')) return

    if (e.pointerType === 'mouse') {
      if (!photoInteractive || !target?.closest('.viewer__zoom')) return
      panSessionRef.current = {
        pointerId: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        lastX: e.clientX,
        lastY: e.clientY,
        moved: false,
        mouse: true,
      }
      try {
        e.currentTarget.setPointerCapture(e.pointerId)
      } catch {
        // ignore
      }
      return
    }

    if (photoInteractive && zoom > 1) {
      panSessionRef.current = {
        pointerId: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        lastX: e.clientX,
        lastY: e.clientY,
        moved: false,
        mouse: false,
      }
      try {
        e.currentTarget.setPointerCapture(e.pointerId)
      } catch {
        // ignore
      }
      return
    }

    swipeRef.current = {
      id: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      t: performance.now(),
      decided: false,
      horizontal: false,
    }
  }

  const onPointerMove = (e: React.PointerEvent) => {
    const panSession = panSessionRef.current
    if (panSession && panSession.pointerId === e.pointerId) {
      if (!panSession.moved) {
        if (Math.hypot(e.clientX - panSession.x, e.clientY - panSession.y) < 4) return
        panSession.moved = true
      }
      if (zoom > 1) {
        e.preventDefault()
        const dx = e.clientX - panSession.lastX
        const dy = e.clientY - panSession.lastY
        panSession.lastX = e.clientX
        panSession.lastY = e.clientY
        setPanning(true)
        setPan((prevPan) => clampPan(prevPan.x + dx, prevPan.y + dy, zoom))
      }
      return
    }

    const s = swipeRef.current
    if (!s || s.id !== e.pointerId) return
    const dx = e.clientX - s.x
    const dy = e.clientY - s.y
    if (!s.decided) {
      if (Math.abs(dx) < 8 && Math.abs(dy) < 8) return
      s.decided = true
      s.horizontal = Math.abs(dx) > Math.abs(dy) * 1.25
      if (!s.horizontal) {
        swipeRef.current = null
        return
      }
    }
    if (!s.horizontal) return
    // 首尾没有下一张时给 0.28 的阻力（橡皮筋）
    const atEdge = (dx < 0 && !nextRef.current) || (dx > 0 && !prevRef.current)
    setDragging(true)
    setDragX(atEdge ? dx * 0.28 : dx)
  }

  const finishPointer = (e: React.PointerEvent, cancelled: boolean) => {
    const panSession = panSessionRef.current
    if (panSession && panSession.pointerId === e.pointerId) {
      panSessionRef.current = null
      setPanning(false)
      if (!cancelled && !panSession.moved) {
        if (panSession.mouse) {
          if (zoom > 1) resetZoom()
          else zoomToPoint(e.clientX, e.clientY)
        } else {
          handlePhotoTap(e.clientX, e.clientY)
        }
      }
      return
    }

    const s = swipeRef.current
    if (!s || s.id !== e.pointerId) return
    swipeRef.current = null
    const dx = e.clientX - s.x
    const dy = e.clientY - s.y
    const dt = Math.max(1, performance.now() - s.t)
    const velocity = Math.abs(dx) / dt
    if (cancelled) {
      setDragging(false)
      setDragX(0)
      return
    }
    if (!s.decided) {
      // 轻点：图片走双击识别 + 单击沉浸；其他媒体直接切换沉浸
      if (Math.abs(dx) < 8 && Math.abs(dy) < 8 && dt < 350) {
        if (photoInteractive) handlePhotoTap(e.clientX, e.clientY)
        else if (!videoInteractive) setImmersive((v) => !v)
      }
      return
    }
    if (!s.horizontal) return
    const threshold = Math.min(110, window.innerWidth * 0.22)
    const flick = velocity > 0.45 && Math.abs(dx) > 36
    const target = dx < 0 ? nextRef.current : prevRef.current
    setDragging(false)
    if ((Math.abs(dx) > threshold || flick) && target) {
      setDragX(0)
      goTo(target)
    } else {
      setDragX(0)
    }
  }

  return {
    immersive,
    setImmersive,
    dragX,
    dragging,
    zoom,
    pan,
    panning,
    zoomBoxRef,
    resetGestures,
    resetZoom,
    zoomToPoint,
    onPointerDown,
    onPointerMove,
    finishPointer,
  }
}
