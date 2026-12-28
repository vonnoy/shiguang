import type { ReactNode } from 'react'

interface AdminPanelProps {
  /** 宽版面板（绝大多数 tab 使用；待整理等窄栏用 false） */
  wide?: boolean
  error?: string | null
  message?: string | null
  onDismissMessage: () => void
  children: ReactNode
}

/** 后台各 tab 的公共外壳：面板容器 + 加载失败提示 + 点击可关闭的 toast。 */
export function AdminPanel({
  wide = false,
  error = null,
  message = null,
  onDismissMessage,
  children,
}: AdminPanelProps) {
  return (
    <div className={`admin-panel${wide ? ' admin-panel--wide' : ''}`}>
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={onDismissMessage}>
          {message}
        </div>
      )}
      {children}
    </div>
  )
}
