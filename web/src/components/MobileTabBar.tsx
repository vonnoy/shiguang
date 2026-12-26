import { Heart, Images, Tv, Upload } from 'lucide-react'
import { NavLink, useLocation } from 'react-router-dom'

const TABS = [
  { to: '/', label: '回忆', icon: Images, end: true },
  { to: '/family', label: '家庭', icon: Heart, end: false },
  { to: '/upload', label: '上传', icon: Upload, end: false },
  { to: '/tv', label: '电视', icon: Tv, end: false },
]

/**
 * 手机端底部 Tab 栏（≤768px 显示，后台 / TV 页面隐藏）。
 * 标准 iOS 风格：四个等宽 Tab，图标 + 小字均匀对齐，选中态使用强调色，安全区适配。
 */
export function MobileTabBar() {
  const loc = useLocation()
  if (loc.pathname.startsWith('/admin') || loc.pathname.startsWith('/tv')) return null

  return (
    <nav className="mobile-tabbar glass" aria-label="主导航">
      {TABS.map(({ to, label, icon: Icon, end }) => (
        <NavLink
          key={to}
          to={to}
          end={end}
          className={({ isActive }) => `mobile-tabbar__item ${isActive ? 'is-active' : ''}`}
        >
          <span className="mobile-tabbar__icon">
            <Icon size={22} strokeWidth={1.8} />
          </span>
          <span className="mobile-tabbar__label">{label}</span>
        </NavLink>
      ))}
    </nav>
  )
}
