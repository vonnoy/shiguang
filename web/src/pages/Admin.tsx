import '../styles/admin.css'
import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { adminApi } from '../api/admin'
import { ApiError } from '../api/client'
import { BackLink } from '../components/IconButtons'
import { AdminAuto } from './admin/AdminAuto'
import { AdminAutoTag } from './admin/AdminAutoTag'
import { AdminCollections } from './admin/AdminCollections'
import { AdminData } from './admin/AdminData'
import { AdminHidden } from './admin/AdminHidden'
import { AdminPosts } from './admin/AdminPosts'
import { AdminQueue } from './admin/AdminQueue'
import { AdminTimeline } from './admin/AdminTimeline'

type Tab = 'queue' | 'autotag' | 'timeline' | 'posts' | 'collections' | 'hidden' | 'auto' | 'data'

const ic = (d: string) => (
  <svg
    viewBox="0 0 24 24"
    width="18"
    height="18"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.7"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
  >
    <path d={d} />
  </svg>
)

const TABS: { id: Tab; label: string; desc: string; icon: React.ReactNode }[] = [
  {
    id: 'queue',
    label: '待整理',
    desc: '还没有整理过的照片和视频，按拍摄日期分组，勾选后批量打标签',
    icon: ic('M4 13h4l2 3h4l2-3h4M4 13l2.5-7h11L20 13v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-5z'),
  },
  {
    id: 'autotag',
    label: '自动打标',
    desc: '按 EXIF 位置和时间自动给照片打地点 / 事件标签，给整理减负',
    icon: ic(
      'M12 3l1.6 4.4L18 9l-4.4 1.6L12 15l-1.6-4.4L6 9l4.4-1.6L12 3zM19 14l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8.8-2.2z',
    ),
  },
  {
    id: 'timeline',
    label: '时间轴',
    desc: '全部媒体按时间铺开，点选多张直接新建草稿帖或加入已有草稿',
    icon: ic('M12 7v5l3 2M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z'),
  },
  {
    id: 'posts',
    label: '帖子',
    desc: '写标题正文、调整媒体顺序和封面，发布、标精选或撤回草稿',
    icon: ic('M6 3h9l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zm2 9h8M8 16h6'),
  },
  {
    id: 'collections',
    label: '合集与标签',
    desc: '标签自动聚合成合集；在这里写简介、选置顶图、管理标签',
    icon: ic('M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z'),
  },
  {
    id: 'hidden',
    label: '被隐藏',
    desc: '浏览者在各自设备上"不再显示"的照片，按原因分组；可恢复或删除原文件',
    icon: ic(
      'M3 3l18 18M10.6 10.6a2 2 0 0 0 2.8 2.8M9.9 5.2A9.7 9.7 0 0 1 12 5c5 0 8.5 4.2 9.8 7a12 12 0 0 1-2.2 3.1M6.3 6.7A12.4 12.4 0 0 0 2.2 12c1.3 2.8 4.8 7 9.8 7 1.3 0 2.5-.3 3.6-.8',
    ),
  },
  {
    id: 'auto',
    label: '自动合集',
    desc: '系统按标签自动整理出的合集（同月同地点 / 事件簇），可固定或忽略',
    icon: ic(
      'M12 3l1.8 4.7L18.5 9l-4.7 1.8L12 15.5l-1.8-4.7L5.5 9l4.7-1.3L12 3zM18.5 15l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9.9-2.1z',
    ),
  },
  {
    id: 'data',
    label: '数据',
    desc: '数据巡检、缺失文件与回收站（保留期内可恢复）',
    icon: ic(
      'M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zm0 6c0 1.7 3.6 3 8 3s8-1.3 8-3M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6',
    ),
  },
]

/**
 * 整理者后台（隐藏路由 /admin，前台不放任何入口）。
 * 管理系统布局：左侧固定导航（手机端是抽屉）+ 顶部标题栏 + 内容区。
 * 口令来自 SHIGUANG_ADMIN_PASSWORD（项目根目录 .env）；没设置时后端返回 404，这里显示"未启用"。
 */
export function AdminPage() {
  const [input, setInput] = useState('')
  const [authed, setAuthed] = useState(false)
  const [openAccess, setOpenAccess] = useState(false)
  const [disabled, setDisabled] = useState(false)
  const [gateError, setGateError] = useState<string | null>(null)
  const [checking, setChecking] = useState(true)
  const [tab, setTab] = useState<Tab>('queue')
  const [drawerOpen, setDrawerOpen] = useState(false)
  // 时间轴 tab → 帖子 tab：圈好图新建草稿后直接打开那篇帖子
  const [postsFocusId, setPostsFocusId] = useState<number | null>(null)
  // 帖子 tab → 时间轴 tab：编辑器里点"去时间轴追加"进入追加模式
  const [appendTarget, setAppendTarget] = useState<{ id: number; title: string } | null>(null)
  const [refreshTick, setRefreshTick] = useState(0)

  const handleAuthError = (e: unknown) => {
    if (e instanceof ApiError && e.status === 404) {
      setDisabled(true)
      setGateError('后台未启用：启动服务时需要设置环境变量 SHIGUANG_ADMIN_PASSWORD')
    } else if (e instanceof ApiError && e.status === 401) {
      setGateError('口令不对')
    } else {
      setGateError(e instanceof Error ? e.message : String(e))
    }
  }

  const verify = async (pw: string) => {
    setChecking(true)
    try {
      await adminApi.login(pw)
      setAuthed(true)
      setGateError(null)
      setDisabled(false)
      setInput('')
    } catch (e) {
      handleAuthError(e)
    } finally {
      setChecking(false)
    }
  }

  // 首次挂载用 Cookie 会话恢复登录状态（口令不落地到浏览器存储）
  useEffect(() => {
    adminApi
      .session()
      .then((s) => {
        setAuthed(true)
        setOpenAccess(!!s.open)
      })
      .catch((e: unknown) => {
        if (e instanceof ApiError && e.status === 404) {
          setDisabled(true)
          setGateError('后台未启用：启动服务时需要设置环境变量 SHIGUANG_ADMIN_PASSWORD')
        }
        // 401 = 未登录，显示口令输入框即可
      })
      .finally(() => setChecking(false))
  }, [])

  // 手机上打开抽屉时按 Esc 关闭
  useEffect(() => {
    if (!drawerOpen) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setDrawerOpen(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [drawerOpen])

  const logout = () => {
    void adminApi.logout().catch(() => {})
    setAuthed(false)
    setInput('')
  }

  const switchTab = (next: Tab) => {
    if (next !== 'timeline') setAppendTarget(null)
    if (next !== 'posts') setPostsFocusId(null)
    setTab(next)
    setDrawerOpen(false)
    setRefreshTick((n) => n + 1)
  }

  if (!authed) {
    return (
      <div className="admin-gate">
        <form
          className="admin-gate__card glass"
          onSubmit={(e) => {
            e.preventDefault()
            if (input) void verify(input)
          }}
        >
          <div className="admin-gate__brand">
            <span className="admin-side__logo">拾</span>
            <span>拾光 · 管理后台</span>
          </div>
          {disabled ? (
            <p className="admin-gate__error">{gateError}</p>
          ) : (
            <>
              <p className="admin-gate__hint">输入整理者口令（登录状态保持 12 小时）</p>
              <input
                type="password"
                autoFocus
                value={input}
                onChange={(e) => setInput(e.target.value)}
                placeholder="整理者口令"
                disabled={checking}
              />
              {gateError && <p className="admin-gate__error">{gateError}</p>}
              <button type="submit" className="btn btn--primary" disabled={checking || !input}>
                {checking ? '验证中…' : '进入后台'}
              </button>
            </>
          )}
          <BackLink to="/" label="回到回忆流" className="admin-gate__back" />
        </form>
      </div>
    )
  }

  const active = TABS.find((t) => t.id === tab) ?? TABS[0]

  return (
    <div className="admin-shell">
      {drawerOpen && <div className="admin-side-mask" onClick={() => setDrawerOpen(false)} />}
      <aside className={`admin-side glass ${drawerOpen ? 'is-open' : ''}`}>
        <div className="admin-side__brand">
          <span className="admin-side__logo">拾</span>
          <div>
            <div className="admin-side__name">拾光</div>
            <div className="admin-side__sub">管理后台</div>
          </div>
        </div>
        <div className="admin-side__section">内容管理</div>
        <nav className="admin-nav" aria-label="后台导航">
          {TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              className={`admin-nav__item ${tab === t.id ? 'is-active' : ''}`}
              onClick={() => switchTab(t.id)}
              aria-current={tab === t.id ? 'page' : undefined}
            >
              <span className="admin-nav__icon">{t.icon}</span>
              <span>{t.label}</span>
            </button>
          ))}
        </nav>
        <div className="admin-side__foot">
          <Link to="/" className="admin-nav__item">
            <span className="admin-nav__icon">
              {ic(
                'M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zm10 3a3 3 0 1 0 0-6 3 3 0 0 0 0 6z',
              )}
            </span>
            <span>查看前台</span>
          </Link>
          <Link to="/upload" className="admin-nav__item">
            <span className="admin-nav__icon">
              {ic('M12 16V5M12 5l-4.5 4.5M12 5l4.5 4.5M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3')}
            </span>
            <span>上传照片</span>
          </Link>
          <a href="/tv" target="_blank" rel="noreferrer" className="admin-nav__item">
            <span className="admin-nav__icon">{ic('M3 5h18v11H3V5zm5 15h8M12 16v4')}</span>
            <span>电视模式</span>
          </a>
        </div>
      </aside>

      <div className="admin-main">
        <header className="admin-header">
          <button
            type="button"
            className="admin-header__menu"
            onClick={() => setDrawerOpen(true)}
            aria-label="打开导航菜单"
          >
            {ic('M4 6h16M4 12h16M4 18h16')}
          </button>
          <div className="admin-header__title">
            <span className="admin-header__name">{active.label}</span>
            <span className="admin-header__desc">{active.desc}</span>
          </div>
          <div className="admin-header__right">
            <span className="admin-user" title="当前身份">
              <span className="admin-user__dot" />
              {openAccess ? '内网免密' : '整理者'}
            </span>
            {!openAccess && (
              <button
                type="button"
                className="nav-icon-btn admin-logout-btn"
                onClick={logout}
                aria-label="退出登录"
                title="退出登录"
              >
                {ic('M15 4h3a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-3M10 17l5-5-5-5M15 12H3')}
              </button>
            )}
          </div>
        </header>

        <main className="admin-content">
          {tab === 'queue' && <AdminQueue key={`q-${refreshTick}`} password="" />}
          {tab === 'autotag' && <AdminAutoTag key={`at-${refreshTick}`} password="" />}
          {tab === 'timeline' && (
            <AdminTimeline
              key={`t-${refreshTick}-${appendTarget?.id ?? 'new'}`}
              password=""
              targetPost={appendTarget}
              onCancelTarget={() => {
                setAppendTarget(null)
                setRefreshTick((n) => n + 1)
              }}
              onOpenPost={(id) => {
                setAppendTarget(null)
                setPostsFocusId(id)
                setTab('posts')
                setRefreshTick((n) => n + 1)
              }}
            />
          )}
          {tab === 'posts' && (
            <AdminPosts
              key={`p-${refreshTick}-${postsFocusId ?? 'none'}`}
              password=""
              focusId={postsFocusId}
              onPickMedia={(post) => {
                setPostsFocusId(null)
                setAppendTarget(post)
                setTab('timeline')
                setRefreshTick((n) => n + 1)
              }}
            />
          )}
          {tab === 'collections' && <AdminCollections key={`c-${refreshTick}`} password="" />}
          {tab === 'hidden' && <AdminHidden key={`h-${refreshTick}`} password="" />}
          {tab === 'auto' && <AdminAuto key={`a-${refreshTick}`} password="" />}
          {tab === 'data' && <AdminData key={`d-${refreshTick}`} password="" />}
        </main>
      </div>
    </div>
  )
}
