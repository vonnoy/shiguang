import { type ReactNode, useEffect, useState } from 'react'
import { useLocation } from 'react-router-dom'
import { ApiError } from '../api/client'
import { viewerApi } from '../api/viewer'

/**
 * 浏览端访问口令门（可选）：
 * - public 模式配置了 SHIGUANG_VIEWER_PASSWORD 时，进入浏览页面前先校验访客会话
 * - 后台 /admin 与上传 /upload 使用各自口令，不受此门阻挡
 * - 内网部署或未配置访客口令时直接放行
 */
export function ViewerGate({ children }: { children: ReactNode }) {
  const location = useLocation()
  const bypass = location.pathname.startsWith('/admin') || location.pathname.startsWith('/upload')
  const [status, setStatus] = useState<'checking' | 'open' | 'gated'>('checking')
  const [pw, setPw] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (bypass) return
    let alive = true
    viewerApi
      .session()
      .then((s) => {
        if (!alive) return
        setStatus(s.required && !s.authenticated ? 'gated' : 'open')
      })
      .catch(() => {
        if (alive) setStatus('open')
      })
    // 会话过期时（任意 API 返回 401 需要访问口令）重新弹出验证门
    const onAuthRequired = () => setStatus('gated')
    window.addEventListener('shiguang:viewer-auth-required', onAuthRequired)
    return () => {
      alive = false
      window.removeEventListener('shiguang:viewer-auth-required', onAuthRequired)
    }
  }, [bypass])

  useEffect(() => {
    if (bypass || status !== 'gated') return
    setError(null)
  }, [bypass, status])

  if (bypass) return <>{children}</>
  if (status === 'checking') return null
  if (status === 'open') return <>{children}</>

  const login = async () => {
    if (!pw) return
    setBusy(true)
    setError(null)
    try {
      await viewerApi.login(pw)
      setPw('')
      setStatus('open')
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) setError('口令不对')
      else if (e instanceof ApiError && e.status === 429) setError('尝试次数过多，请稍后再试')
      else setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="admin-gate">
      <form
        className="admin-gate__card glass"
        onSubmit={(e) => {
          e.preventDefault()
          void login()
        }}
      >
        <div className="admin-gate__brand">
          <span className="admin-side__logo">拾</span>
          <span>拾光 · 家庭回忆</span>
        </div>
        <p className="admin-gate__hint">请输入访问口令（验证后本设备 12 小时内无需重复输入）</p>
        <input
          type="password"
          autoFocus
          value={pw}
          onChange={(e) => setPw(e.target.value)}
          placeholder="访问口令"
          disabled={busy}
        />
        {error && <p className="admin-gate__error">{error}</p>}
        <button type="submit" className="btn btn--primary" disabled={busy || !pw}>
          {busy ? '验证中…' : '进入拾光'}
        </button>
      </form>
    </div>
  )
}
