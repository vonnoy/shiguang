import { useEffect, useRef, useState } from 'react'
import { apiUrl } from '../api/client'
import type { MediaItem } from '../api/types'
import { useViewUrl } from '../hooks/useViewUrl'
import { MediaErrorPanel, MediaLoader } from './MediaState'

interface Props {
  item: MediaItem
  className?: string
  alt?: string
  loading?: 'lazy' | 'eager'
  draggable?: boolean
}

type LoadStatus = 'pending' | 'loading' | 'loaded' | 'error'

/**
 * 带加载动画与失败重试的图片。HEIC 等需要代理的照片在生成缓存期间先用缩略图做背景，
 * 好了之后无缝换成原图（代理）；原图加载中显示加载动画，失败时展示失败卡片并可重试。
 */
export function ViewImage({ item, className = '', alt = '', loading, draggable }: Props) {
  const view = useViewUrl(item)
  const [status, setStatus] = useState<LoadStatus>(view.ready ? 'loading' : 'pending')
  const [attempt, setAttempt] = useState(0)
  const imgRef = useRef<HTMLImageElement>(null)
  const thumbBg = item.thumb_url
    ? { backgroundImage: `url(${apiUrl(item.thumb_url)})` }
    : undefined

  // 切换媒体或代理就绪状态时重置加载状态
  useEffect(() => {
    setAttempt(0)
    setStatus(view.ready ? 'loading' : 'pending')
  }, [view.ready, view.url, item.id])

  // 浏览器缓存命中时 onLoad 可能早于监听，挂载后补查一次 complete
  useEffect(() => {
    if (!view.ready || status !== 'loading') return
    const raf = window.requestAnimationFrame(() => {
      const img = imgRef.current
      if (!img || !img.complete) return
      setStatus(img.naturalWidth > 0 ? 'loaded' : 'error')
    })
    return () => window.cancelAnimationFrame(raf)
  }, [view.ready, view.url, status, attempt])

  if (view.failed) {
    return (
      <div className={`view-pending view-failed ${className}`} style={thumbBg} aria-label="预览准备失败">
        <MediaErrorPanel
          icon="photo"
          title="预览准备失败"
          description={view.error}
          onRetry={view.retry}
        />
      </div>
    )
  }

  if (!view.ready) {
    return (
      <div
        className={`view-pending ${className}`}
        style={thumbBg}
        aria-label="正在准备预览"
      >
        <MediaLoader
          label={
            typeof view.progress === 'number'
              ? `正在准备预览… ${view.progress}%`
              : '正在准备预览…'
          }
        />
      </div>
    )
  }

  const isLoading = status === 'loading'
  const isError = status === 'error'
  const src =
    attempt > 0
      ? `${view.url}${view.url.includes('?') ? '&' : '?'}_r=${attempt}`
      : view.url

  return (
    <div
      className={`view-image ${className}${isLoading ? ' is-loading' : ''}${isError ? ' is-error' : ''}`}
      style={isLoading || isError ? thumbBg : undefined}
    >
      <img
        key={`${view.url}-${attempt}`}
        ref={imgRef}
        className="view-image__img"
        src={src}
        alt={alt}
        loading={loading}
        decoding="async"
        draggable={draggable}
        onLoad={() => setStatus('loaded')}
        onError={() => setStatus('error')}
      />
      {isLoading && (
        <div className="media-overlay media-overlay--loading">
          <MediaLoader label="正在加载图片…" />
        </div>
      )}
      {isError && (
        <div className="media-overlay media-overlay--error">
          <MediaErrorPanel
            icon="photo"
            title="图片加载失败"
            description="文件可能已被移动，或预览服务暂时不可用"
            onRetry={() => {
              setStatus('loading')
              setAttempt((n) => n + 1)
            }}
          />
        </div>
      )}
    </div>
  )
}
