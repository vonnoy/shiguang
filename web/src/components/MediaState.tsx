interface LoaderProps {
  label?: string
}

/** 媒体加载动画：暖金色双环 + 呼吸光核（零依赖 CSS 动画）。 */
export function MediaLoader({ label = '正在加载…' }: LoaderProps) {
  return (
    <div className="media-loader" role="status" aria-live="polite">
      <div className="media-loader__orb" aria-hidden="true">
        <span className="media-loader__ring media-loader__ring--outer" />
        <span className="media-loader__ring media-loader__ring--inner" />
        <span className="media-loader__core" />
      </div>
      {label && <span className="media-loader__label">{label}</span>}
    </div>
  )
}

interface ErrorProps {
  title?: string
  description?: string
  icon?: 'video' | 'photo'
  retryLabel?: string
  onRetry?: () => void
}

/** 媒体加载失败卡片：图标 + 说明 + 重试按钮。 */
export function MediaErrorPanel({
  title = '加载失败',
  description,
  icon = 'video',
  retryLabel = '重新加载',
  onRetry,
}: ErrorProps) {
  return (
    <div className="media-error" role="alert">
      <div className="media-error__icon" aria-hidden="true">
        {icon === 'video' ? (
          <svg
            viewBox="0 0 24 24"
            width="23"
            height="23"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <rect x="3" y="5" width="18" height="14" rx="3" />
            <path d="M9.5 9.5l5 2.5-5 2.5v-5z" />
            <path d="M4 20L20 4" />
          </svg>
        ) : (
          <svg
            viewBox="0 0 24 24"
            width="23"
            height="23"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <rect x="3" y="4.5" width="18" height="15" rx="3" />
            <circle cx="8.5" cy="10" r="1.5" />
            <path d="M4 17l4.5-4 3.5 3 3-2.5L20 17" />
          </svg>
        )}
      </div>
      <div className="media-error__title">{title}</div>
      {description && <p className="media-error__desc">{description}</p>}
      {onRetry && (
        <button type="button" className="media-error__retry" onClick={onRetry}>
          <svg
            viewBox="0 0 24 24"
            width="14"
            height="14"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M20 11a8 8 0 1 0-2.3 6.3" />
            <path d="M20 4v7h-7" />
          </svg>
          <span>{retryLabel}</span>
        </button>
      )}
    </div>
  )
}
