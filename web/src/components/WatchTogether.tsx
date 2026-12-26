import { AnimatePresence, motion } from 'motion/react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { apiUrl } from '../api/client'
import { mediaApi } from '../api/media'
import type { MediaItem } from '../api/types'
import { useViewUrl } from '../hooks/useViewUrl'
import { CloseButton } from './IconButtons'
import { MediaErrorPanel, MediaLoader } from './MediaState'
import { VideoPlayer } from './VideoPlayer'

interface Props {
  title: string
  items: MediaItem[]
  startIndex?: number
  onClose: () => void
}

/** 图片自动翻页间隔（毫秒） */
const PHOTO_MS = 4500

/**
 * 「一起看」：全屏自动轮播，适合投屏到电视或平板放桌上两个人一起看。
 * - 图片停留 4.5 秒自动翻页（顶部有进度条）；视频自动播放，播完自动翻下一张
 * - 空格/按钮暂停，← → 切换，Esc 退出；触摸左右滑动切换
 * - 循环播放；提前预加载下一张图片；`prefers-reduced-motion` 下默认暂停不自动翻
 */
export function WatchTogether({ title, items, startIndex = 0, onClose }: Props) {
  const [index, setIndex] = useState(() =>
    items.length === 0 ? 0 : Math.min(Math.max(0, startIndex), items.length - 1),
  )
  const [paused, setPaused] = useState(
    () => window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  )
  const current = items[index]
  const view = useViewUrl(current)

  const go = useCallback(
    (delta: number) => {
      if (items.length === 0) return
      setIndex((i) => (i + delta + items.length) % items.length)
    },
    [items.length],
  )

  // 图片自动翻页；视频交给 onEnded；代理还没准备好时不计时
  useEffect(() => {
    if (paused || !current || current.kind === 'video' || !view.ready) return
    const timer = window.setTimeout(() => go(1), PHOTO_MS)
    return () => window.clearTimeout(timer)
  }, [index, paused, current, go, view.ready])

  // 预加载下一张（图片；需要代理的提前触发转码）
  useEffect(() => {
    const next = items[(index + 1) % items.length]
    if (!next || next.kind !== 'photo') return
    if (next.view_state === 'ready') {
      const img = new Image()
      img.src = apiUrl(next.view_url)
    } else {
      void mediaApi.prepare(next.id).catch(() => {})
    }
  }, [index, items])

  // 键盘控制
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose()
      } else if (e.key === 'ArrowRight') {
        go(1)
      } else if (e.key === 'ArrowLeft') {
        go(-1)
      } else if (e.key === ' ') {
        e.preventDefault()
        setPaused((p) => !p)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [go, onClose])

  // 打开时锁住页面滚动
  useEffect(() => {
    const prev = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    return () => {
      document.body.style.overflow = prev
    }
  }, [])

  // 触摸左右滑动
  const swipeRef = useRef<{ x: number; y: number } | null>(null)
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.pointerType !== 'mouse') swipeRef.current = { x: e.clientX, y: e.clientY }
  }
  const onPointerUp = (e: React.PointerEvent) => {
    const s = swipeRef.current
    swipeRef.current = null
    if (!s) return
    const dx = e.clientX - s.x
    const dy = e.clientY - s.y
    if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.4) go(dx < 0 ? 1 : -1)
  }

  if (!current) return null

  const backdropUrl = current.thumb_url ?? (current.kind === 'photo' ? current.view_url : null)
  const pendingStyle = current.thumb_url
    ? { backgroundImage: `url(${apiUrl(current.thumb_url)})` }
    : undefined

  return createPortal(
    <div className="watch" role="dialog" aria-modal="true" aria-label={`一起看：${title}`}>
      <AnimatePresence initial={false}>
        {backdropUrl && (
          <motion.div
            key={`watch-bg-${current.id}`}
            className="watch__backdrop"
            style={{ backgroundImage: `url(${apiUrl(backdropUrl)})` }}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 1, ease: 'easeOut' }}
          />
        )}
      </AnimatePresence>

      <div className="watch__bar glass">
        <div className="watch__title">{title}</div>
        <div className="watch__count">
          {index + 1} / {items.length}
        </div>
        <CloseButton onClick={onClose} label="退出一起看（Esc）" />
      </div>

      <div className="watch__stage" onPointerDown={onPointerDown} onPointerUp={onPointerUp}>
        <AnimatePresence initial={false} mode="sync">
          <motion.div
            key={current.id}
            className="watch__slide"
            initial={{ opacity: 0, scale: 1.03 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 1.01, transition: { duration: 0.65, ease: 'easeOut' } }}
            transition={{
              opacity: { duration: 0.85, ease: 'easeOut' },
              scale: { duration: 1.4, ease: [0.16, 1, 0.3, 1] },
            }}
          >
            {view.failed ? (
              <div className="watch__media watch__pending" style={pendingStyle}>
                <MediaErrorPanel
                  icon={current.kind === 'photo' ? 'photo' : 'video'}
                  title="预览准备失败"
                  description={view.error}
                  onRetry={view.retry}
                />
              </div>
            ) : !view.ready ? (
              <div className="watch__media watch__pending" style={pendingStyle}>
                <MediaLoader
                  label={
                    typeof view.progress === 'number'
                      ? `正在准备预览… ${view.progress}%`
                      : '正在准备预览…'
                  }
                />
              </div>
            ) : current.kind === 'video' ? (
              <VideoPlayer
                key={current.id}
                className="watch__video-wrap"
                videoClassName="watch__media"
                src={view.url}
                poster={current.thumb_url ? apiUrl(current.thumb_url) : undefined}
                autoPlay={!paused}
                paused={paused}
                controls={false}
                keyboard={false}
                preload="auto"
                onEnded={() => go(1)}
              />
            ) : (
              <img
                key={current.id}
                className="watch__media watch__media--photo"
                src={view.url}
                alt=""
                draggable={false}
              />
            )}
          </motion.div>
        </AnimatePresence>
      </div>

      {!paused && current.kind === 'photo' && view.ready && (
        <div
          key={`progress-${index}`}
          className="watch__progress"
          style={{ animationDuration: `${PHOTO_MS}ms` }}
        />
      )}

      <div className="watch__controls glass">
        <button
          type="button"
          className="watch__btn"
          onClick={() => go(-1)}
          aria-label="上一张"
          title="上一张（←）"
        >
          <svg
            viewBox="0 0 24 24"
            width="22"
            height="22"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M15 5l-7 7 7 7" />
          </svg>
        </button>
        <button
          type="button"
          className="watch__btn watch__btn--main"
          onClick={() => setPaused((p) => !p)}
          aria-label={paused ? '继续播放' : '暂停'}
        >
          {paused ? (
            <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor" aria-hidden="true">
              <path d="M8 5.2v13.6L19 12 8 5.2z" />
            </svg>
          ) : (
            <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
              <rect x="6.5" y="4.5" width="4" height="15" rx="1.2" />
              <rect x="13.5" y="4.5" width="4" height="15" rx="1.2" />
            </svg>
          )}
        </button>
        <button
          type="button"
          className="watch__btn"
          onClick={() => go(1)}
          aria-label="下一张"
          title="下一张（→）"
        >
          <svg
            viewBox="0 0 24 24"
            width="22"
            height="22"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M9 5l7 7-7 7" />
          </svg>
        </button>
      </div>
      <div className="watch__hint">← → 切换 · 空格暂停 · Esc 退出</div>
    </div>,
    document.body,
  )
}
