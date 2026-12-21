import { Link } from 'react-router-dom'

const ICON = {
  viewBox: '0 0 24 24',
  width: 20,
  height: 20,
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.9,
  strokeLinecap: 'round' as const,
  strokeLinejoin: 'round' as const,
  'aria-hidden': true,
}

/** 圆形毛玻璃图标按钮：返回上一页/回到首页（无文字，移动端更清爽）。 */
export function BackButton({
  onClick,
  label = '返回',
  className = '',
}: {
  onClick: () => void
  label?: string
  className?: string
}) {
  return (
    <button
      type="button"
      className={`nav-icon-btn ${className}`}
      onClick={onClick}
      aria-label={label}
      title={label}
    >
      <svg {...ICON}>
        <path d="M19 12H5" />
        <path d="M11 6l-6 6 6 6" />
      </svg>
    </button>
  )
}

/** 圆形毛玻璃返回链接（用于独立页回到指定路由）。 */
export function BackLink({
  to,
  label = '返回',
  className = '',
}: {
  to: string
  label?: string
  className?: string
}) {
  return (
    <Link to={to} className={`nav-icon-btn ${className}`} aria-label={label} title={label}>
      <svg {...ICON}>
        <path d="M19 12H5" />
        <path d="M11 6l-6 6 6 6" />
      </svg>
    </Link>
  )
}

/** 圆形毛玻璃关闭/退出图标按钮。 */
export function CloseButton({
  onClick,
  label = '关闭',
  className = '',
}: {
  onClick: () => void
  label?: string
  className?: string
}) {
  return (
    <button
      type="button"
      className={`nav-icon-btn ${className}`}
      onClick={onClick}
      aria-label={label}
      title={label}
    >
      <svg {...ICON}>
        <path d="M6 6l12 12M18 6L6 18" />
      </svg>
    </button>
  )
}
