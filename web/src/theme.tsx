import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react'

export type ThemeMode = 'system' | 'light' | 'dark'
export type ResolvedTheme = 'light' | 'dark'

const THEME_KEY = 'shiguang.theme'
const LARGE_TEXT_KEY = 'shiguang.largeText'

export type Daypart = 'morning' | 'day' | 'dusk' | 'night'

/** 当前时段：清晨 5-10、白天 10-17、黄昏 17-20、夜晚 20-5（支持 ?daypart= 预览） */
function readDaypart(): Daypart {
  try {
    const qp = new URLSearchParams(window.location.search).get('daypart')
    if (qp === 'morning' || qp === 'day' || qp === 'dusk' || qp === 'night') return qp
  } catch {
    // ignore
  }
  const h = new Date().getHours()
  if (h >= 5 && h < 10) return 'morning'
  if (h >= 10 && h < 17) return 'day'
  if (h >= 17 && h < 20) return 'dusk'
  return 'night'
}

interface ThemeContextValue {
  mode: ThemeMode
  resolved: ResolvedTheme
  setMode: (mode: ThemeMode) => void
  largeText: boolean
  setLargeText: (on: boolean) => void
}

const ThemeContext = createContext<ThemeContextValue | null>(null)

function readMode(): ThemeMode {
  try {
    const qp = new URLSearchParams(window.location.search).get('theme')
    if (qp === 'light' || qp === 'dark' || qp === 'system') return qp
    const v = globalThis.localStorage?.getItem(THEME_KEY)
    if (v === 'light' || v === 'dark' || v === 'system') return v
  } catch {
    // ignore
  }
  return 'system'
}

function readLargeText(): boolean {
  try {
    return globalThis.localStorage?.getItem(LARGE_TEXT_KEY) === '1'
  } catch {
    return false
  }
}

function systemTheme(): ResolvedTheme {
  if (typeof window === 'undefined' || !window.matchMedia) return 'dark'
  return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark'
}

/**
 * 三态主题（跟随系统 / 浅色 / 深色）+ 大字模式，写入 <html data-theme> 供 CSS 变量切换。
 * 字号两档：normal（默认，沿用原「大字模式」尺寸）/ large（在默认基础上再放大一档）。
 */
export function ThemeProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<ThemeMode>(() => readMode())
  const [system, setSystem] = useState<ResolvedTheme>(() => systemTheme())
  const [largeText, setLargeState] = useState<boolean>(() => readLargeText())

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return
    const mq = window.matchMedia('(prefers-color-scheme: light)')
    const onChange = () => setSystem(mq.matches ? 'light' : 'dark')
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [])

  const resolved: ResolvedTheme = mode === 'system' ? system : mode

  // 背景氛围随时段变化：只更新 <html data-daypart>，由 CSS 变量切换配色
  useEffect(() => {
    const apply = () => {
      document.documentElement.dataset.daypart = readDaypart()
    }
    apply()
    const timer = window.setInterval(apply, 5 * 60 * 1000)
    const onVisible = () => {
      if (!document.hidden) apply()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [])

  useEffect(() => {
    const html = document.documentElement
    html.dataset.theme = resolved
    html.dataset.themeMode = mode
    html.dataset.textSize = largeText ? 'large' : 'normal'
    html.style.colorScheme = resolved
    const meta = document.querySelector('meta[name="theme-color"]')
    if (meta) meta.setAttribute('content', resolved === 'dark' ? '#070a12' : '#f5f6fa')
  }, [resolved, mode, largeText])

  const setMode = useCallback((next: ThemeMode) => {
    setModeState(next)
    try {
      globalThis.localStorage?.setItem(THEME_KEY, next)
    } catch {
      // ignore
    }
  }, [])

  const setLargeText = useCallback((on: boolean) => {
    setLargeState(on)
    try {
      globalThis.localStorage?.setItem(LARGE_TEXT_KEY, on ? '1' : '0')
    } catch {
      // ignore
    }
  }, [])

  const value = useMemo(
    () => ({ mode, resolved, setMode, largeText, setLargeText }),
    [mode, resolved, setMode, largeText, setLargeText],
  )

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>
}

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext)
  if (!ctx) throw new Error('useTheme 必须在 ThemeProvider 里使用')
  return ctx
}
