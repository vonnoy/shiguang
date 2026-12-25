import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { useVirtualizer } from '@tanstack/react-virtual'
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  Bookmark,
  CalendarDays,
  Check,
  ChevronRight,
  Download,
  EyeOff,
  Grid2x2,
  Grid3x3,
  LayoutGrid,
  MoreHorizontal,
  Search,
  Upload,
  X,
} from 'lucide-react'
import { discoverApi } from '../api/discover'
import { interactionApi } from '../api/interactions'
import { mediaApi } from '../api/media'
import type { ArchiveYear, MediaItem } from '../api/types'
import { useInfiniteFeed } from '../hooks/useInfiniteFeed'
import { useScrollRestoration } from '../hooks/useScrollRestoration'
import { useHome } from '../hooks/useHome'
import { useHide } from '../components/HideProvider'
import { MediaCard } from '../components/MediaCard'
import { PostTile } from '../components/PostTile'
import { HomeSections } from '../components/HomeSections'
import { SearchOverlay } from '../components/SearchOverlay'
import { BrandMark } from '../components/BrandMark'
import { DisplaySettingsButton, DisplaySettingsContent } from '../components/DisplaySettings'
import { useToast } from '../components/ui/Toast'
import { Sheet } from '../components/ui/Sheet'
import {
  buildRows,
  compactColumns,
  compactLayout,
  densityLayout,
  layoutFor,
  COMPACT_LEVELS,
  HOME_ESTIMATE,
  type CompactLevel,
  type GridDensity,
  type GridStyle,
  type Row,
} from './timeline/layout'
import { ArchivePanel } from './timeline/ArchivePanel'

const MOBILE_COLS_KEY = 'shiguang.mobileCols'
const DENSITY_KEY = 'shiguang.gridDensity'
const GRID_STYLE_KEY = 'shiguang.gridStyle'
const COMPACT_LEVEL_KEY = 'shiguang.compactLevel'

function readMobileCols(): 2 | 3 {
  try {
    return localStorage.getItem(MOBILE_COLS_KEY) === '2' ? 2 : 3
  } catch {
    return 3
  }
}

const DENSITY_OPTIONS: { id: GridDensity; label: string; hint: string; cells: number }[] = [
  { id: 'dense', label: '超紧凑', hint: '一屏看更多照片', cells: 8 },
  { id: 'compact', label: '紧凑', hint: '小尺寸缩略图', cells: 6 },
  { id: 'comfortable', label: '舒适', hint: '默认均衡尺寸', cells: 4 },
  { id: 'spacious', label: '宽松', hint: '大图沉浸浏览', cells: 4 },
]

const GRID_STYLE_OPTIONS: { id: GridStyle; label: string; hint: string }[] = [
  { id: 'card', label: '卡片画廊', hint: '留白圆角，慢慢欣赏' },
  { id: 'compact', label: '紧凑相册', hint: '照片紧挨排列，翻找更快' },
]

const COMPACT_OPTIONS: { id: CompactLevel; label: string; hint: string }[] = [
  { id: 'large', label: '大图', hint: '缩略图大，一眼看清' },
  { id: 'medium', label: '标准', hint: '日常浏览' },
  { id: 'small', label: '小图', hint: '一屏看更多' },
  { id: 'tiny', label: '超小', hint: '照片多时快速定位' },
]

/** 弹层里的示意图格子列数（与真实屏宽列数无关，仅用于示意疏密） */
const COMPACT_PREVIEW_COLS: Record<CompactLevel, number> = {
  large: 3,
  medium: 4,
  small: 5,
  tiny: 6,
}

function readDensity(): GridDensity {
  try {
    const v = localStorage.getItem(DENSITY_KEY)
    if (v === 'dense' || v === 'compact' || v === 'comfortable' || v === 'spacious') return v
  } catch {
    // ignore
  }
  return 'comfortable'
}

function readGridStyle(): GridStyle {
  try {
    return localStorage.getItem(GRID_STYLE_KEY) === 'compact' ? 'compact' : 'card'
  } catch {
    return 'card'
  }
}

function readCompactLevel(): CompactLevel {
  try {
    const v = localStorage.getItem(COMPACT_LEVEL_KEY)
    if (v && (COMPACT_LEVELS as string[]).includes(v)) return v as CompactLevel
  } catch {
    // ignore
  }
  return 'large'
}

export function Timeline() {
  // 帖子详情里"在时间轴中查看"会带 ?focus=media:{id}：从这张媒体开始取流并高亮
  // 年月跳转用 ?date=YYYY-MM
  const [searchParams, setSearchParams] = useSearchParams()
  const focusRaw = searchParams.get('focus')
  const parsedFocus = focusRaw && focusRaw.startsWith('media:') ? Number(focusRaw.slice(6)) : NaN
  const anchor = Number.isFinite(parsedFocus) && parsedFocus > 0 ? parsedFocus : undefined
  const dateRaw = searchParams.get('date')
  const parsedDate = dateRaw && /^\d{4}-\d{2}$/.test(dateRaw) ? dateRaw : null
  const anchorTs = useMemo(() => {
    if (!parsedDate) return undefined
    const [y, m] = parsedDate.split('-').map(Number)
    if (!y || !m) return undefined
    // 该月最后一天 23:59:59（本地时区）
    return Math.floor(new Date(y, m, 0, 23, 59, 59).getTime() / 1000)
  }, [parsedDate])
  const [archive, setArchive] = useState<ArchiveYear[] | null>(null)
  const [archiveOpen, setArchiveOpen] = useState(false)
  const [searchOpen, setSearchOpen] = useState(false)
  const [mobileCols, setMobileCols] = useState<2 | 3>(() => readMobileCols())
  const [density, setDensity] = useState<GridDensity>(() => readDensity())
  const [gridStyle, setGridStyle] = useState<GridStyle>(() => readGridStyle())
  const [compactLevel, setCompactLevel] = useState<CompactLevel>(() => readCompactLevel())
  const [densityOpen, setDensityOpen] = useState(false)
  const [toolsOpen, setToolsOpen] = useState(false)
  const densityRef = useRef<HTMLDivElement>(null)
  const [selectedIds, setSelectedIds] = useState<Set<number>>(() => new Set())
  const [selecting, setSelecting] = useState(false)
  const { showToast } = useToast()

  // 年月跳转面板的数据延迟到第一次打开时再拉（全表分组统计，不必在首屏就占用请求与数据库）
  useEffect(() => {
    if (!archiveOpen || archive !== null) return
    let cancelled = false
    discoverApi
      .archive()
      .then((data) => {
        if (!cancelled) setArchive(data)
      })
      .catch(() => {
        if (!cancelled) setArchive([])
      })
    return () => {
      cancelled = true
    }
  }, [archiveOpen, archive])

  // 年月面板：Esc 关闭；全局按 "/" 或 ⌘K/Ctrl+K 打开搜索（输入框里不拦截）
  useEffect(() => {
    if (!archiveOpen) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setArchiveOpen(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [archiveOpen])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null
      const inInput =
        !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setSearchOpen(true)
        return
      }
      if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey) return
      if (inInput) return
      e.preventDefault()
      setSearchOpen(true)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const {
    items,
    direction,
    setDirection,
    initialLoading,
    loadingMore,
    error,
    hasMore,
    loadMore,
    reload: reloadFeed,
  } = useInfiniteFeed('desc', anchor, anchorTs)
  const { overview, reload: reloadHome } = useHome()
  // 隐藏成功一次就重拉混合流和首页区块（隐藏的媒体由服务端按设备过滤掉）
  const { tick: hideTick } = useHide()
  useEffect(() => {
    if (hideTick > 0) {
      reloadFeed()
      reloadHome()
    }
    // 只在隐藏计数变化时触发
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hideTick])

  // 新入库提示——发现今天新增数量比首次加载时多了，浮出"有新照片 N 张 · 点击刷新"
  const [ingestBase, setIngestBase] = useState<{ date: string; count: number } | null>(null)
  useEffect(() => {
    if (!overview) return
    setIngestBase((prev) => {
      if (!prev || prev.date !== overview.today_date) {
        return { date: overview.today_date, count: overview.ingest.count }
      }
      return prev
    })
  }, [overview])
  const freshCount =
    overview && ingestBase && ingestBase.date === overview.today_date
      ? Math.max(0, overview.ingest.count - ingestBase.count)
      : 0

  const scrollRef = useRef<HTMLDivElement>(null)
  useScrollRestoration(scrollRef, {
    ready: !initialLoading && items.length > 0 && overview !== null,
    disabled: anchor !== undefined || anchorTs !== undefined,
    hasMore,
    loadingMore,
    loadMore,
  })
  // 年月跳转生效时滚到顶部
  useEffect(() => {
    if (anchorTs !== undefined) scrollRef.current?.scrollTo({ top: 0 })
  }, [anchorTs])
  const [width, setWidth] = useState(() => Math.max(320, window.innerWidth))

  useEffect(() => {
    const el = scrollRef.current
    if (!el) return
    setWidth(el.clientWidth)
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) setWidth(entry.contentRect.width)
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const baseL = layoutFor(width)
  const isPhone = width < 560
  const isCompact = gridStyle === 'compact'
  const L = isCompact
    ? compactLayout(baseL)
    : width >= 560
      ? densityLayout(baseL, density)
      : baseL
  const columns = isCompact
    ? compactColumns(width, compactLevel)
    : isPhone
      ? mobileCols
      : Math.max(L.minCols, Math.floor((width - L.pad * 2 + L.gap) / (L.minCell + L.gap)))
  const cell = Math.max(
    isCompact ? 40 : 72,
    Math.floor((width - L.pad * 2 - L.gap * (columns - 1)) / columns),
  )
  // 跳转到某年某月时隐藏顶部"今天/那年今日"区块，直接看那个月的流
  const rows = useMemo(
    () => buildRows(items, columns, anchorTs === undefined, !isCompact),
    [items, columns, anchorTs, isCompact],
  )

  const chooseMobileCols = (next: 2 | 3) => {
    setMobileCols(next)
    try {
      localStorage.setItem(MOBILE_COLS_KEY, String(next))
    } catch {
      // ignore
    }
  }
  const toggleMobileCols = () => chooseMobileCols(mobileCols === 3 ? 2 : 3)
  const chooseDensity = (next: GridDensity) => {
    setDensity(next)
    setDensityOpen(false)
    try {
      localStorage.setItem(DENSITY_KEY, next)
    } catch {
      // ignore
    }
  }
  const chooseGridStyle = (next: GridStyle) => {
    setGridStyle(next)
    try {
      localStorage.setItem(GRID_STYLE_KEY, next)
    } catch {
      // ignore
    }
  }
  const chooseCompactLevel = (next: CompactLevel) => {
    setCompactLevel(next)
    try {
      localStorage.setItem(COMPACT_LEVEL_KEY, next)
    } catch {
      // ignore
    }
  }

  useEffect(() => {
    if (!densityOpen) return
    const onDown = (e: PointerEvent) => {
      if (!densityRef.current?.contains(e.target as Node)) setDensityOpen(false)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setDensityOpen(false)
    }
    document.addEventListener('pointerdown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('pointerdown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [densityOpen])

  const jumpTo = (year: number, month: string) => {
    const next = new URLSearchParams(searchParams)
    next.delete('focus')
    next.set('date', `${year}-${month}`)
    setSearchParams(next)
    setArchiveOpen(false)
    scrollRef.current?.scrollTo({ top: 0 })
  }

  const clearJump = () => {
    const next = new URLSearchParams(searchParams)
    next.delete('date')
    setSearchParams(next)
    scrollRef.current?.scrollTo({ top: 0 })
  }

  const refreshNew = () => {
    if (overview) setIngestBase({ date: overview.today_date, count: overview.ingest.count })
    if (parsedDate) {
      clearJump()
    } else {
      reloadFeed()
    }
    reloadHome()
    scrollRef.current?.scrollTo({ top: 0, behavior: 'smooth' })
  }

  // ---- 下拉刷新（手机）：滚动到顶部继续下拉超过阈值松手刷新 ----
  const pullStartRef = useRef<number | null>(null)
  const [pull, setPull] = useState(0)
  const refreshingRef = useRef(false)
  const onTouchStart = (e: React.TouchEvent) => {
    if (scrollRef.current && scrollRef.current.scrollTop <= 0) {
      pullStartRef.current = e.touches[0]?.clientY ?? null
    } else {
      pullStartRef.current = null
    }
  }
  const onTouchMove = (e: React.TouchEvent) => {
    if (pullStartRef.current === null) return
    const dy = (e.touches[0]?.clientY ?? 0) - pullStartRef.current
    if (dy > 0 && (scrollRef.current?.scrollTop ?? 0) <= 0) {
      setPull(Math.min(84, dy * 0.45))
    } else {
      setPull(0)
    }
  }
  const onTouchEnd = () => {
    const trigger = pull > 54 && !refreshingRef.current
    pullStartRef.current = null
    setPull(0)
    if (trigger) {
      refreshingRef.current = true
      if (overview) setIngestBase({ date: overview.today_date, count: overview.ingest.count })
      reloadFeed()
      reloadHome()
      window.setTimeout(() => {
        refreshingRef.current = false
      }, 900)
    }
  }

  // ---- 多选 ----
  const mediaItemsById = useMemo(() => {
    const map = new Map<number, MediaItem>()
    for (const it of items) {
      if (it.type === 'media') map.set(it.id, it)
    }
    return map
  }, [items])

  const selectionMode = selecting || selectedIds.size > 0
  // 稳定引用：配合 MediaCard 的 React.memo，翻页追加 / 多选变化时未受影响的卡片不重渲染
  const enterSelect = useCallback((item: MediaItem) => {
    setSelecting(true)
    setSelectedIds((prev) => new Set(prev).add(item.id))
  }, [])
  const toggleSelect = useCallback((item: MediaItem) => {
    setSelectedIds((prev) => {
      const next = new Set(prev)
      if (next.has(item.id)) next.delete(item.id)
      else next.add(item.id)
      return next
    })
  }, [])
  const exitSelect = () => {
    setSelecting(false)
    setSelectedIds(new Set())
  }
  const selectedMedia = () =>
    Array.from(selectedIds)
      .map((id) => mediaItemsById.get(id))
      .filter((x): x is MediaItem => !!x)

  const batchPick = async () => {
    const list = selectedMedia()
    if (list.length === 0) return
    try {
      const current = new Set((await interactionApi.picks()).map((p) => p.id))
      const toAdd = list.filter((it) => !current.has(it.id))
      if (toAdd.length === 0) {
        showToast('选中的照片都已在家庭片单中')
      } else {
        await Promise.all(toAdd.map((it) => interactionApi.togglePick(it.id)))
        showToast(`已把 ${toAdd.length} 张加入家庭片单`)
      }
      exitSelect()
    } catch (e) {
      showToast(`加入片单失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    }
  }

  const batchDownload = () => {
    const list = selectedMedia()
    if (list.length === 0) return
    for (const it of list) {
      const a = document.createElement('a')
      a.href = it.file_url
      a.download = `${it.kind === 'video' ? 'video' : 'photo'}-${it.id}`
      a.rel = 'noopener'
      document.body.appendChild(a)
      a.click()
      a.remove()
    }
    showToast(`已开始下载 ${list.length} 个原文件`)
    exitSelect()
  }

  const batchHide = async () => {
    const list = selectedMedia()
    if (list.length === 0) return
    try {
      await Promise.all(list.map((it) => mediaApi.hide(it.id, 'private')))
      exitSelect()
      reloadFeed()
      reloadHome()
      try {
        navigator.vibrate?.(10)
      } catch {
        // ignore
      }
      showToast(`已在这台设备上隐藏 ${list.length} 张`, {
        actionLabel: '撤销',
        duration: 6500,
        onAction: async () => {
          try {
            await Promise.all(list.map((it) => mediaApi.unhide(it.id)))
            reloadFeed()
            reloadHome()
            showToast('已撤销隐藏')
          } catch {
            showToast('撤销失败，请刷新页面重试', { tone: 'danger' })
          }
        },
      })
    } catch (e) {
      showToast(`隐藏失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    }
  }

  const anchorLabel = parsedDate
    ? `${Number(parsedDate.slice(0, 4))}年${Number(parsedDate.slice(5, 7))}月`
    : ''

  const rowHeight = (row: Row) =>
    row.type === 'home' ? HOME_ESTIMATE : row.type === 'header' ? L.header : cell + L.gap

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (index) => rowHeight(rows[index]),
    overscan: 4,
  })
  // 宽度/列数变化时重算行高；measure() 会清空已测量缓存，需立刻重新测量首页区块，
  // 否则其高度退回估算值，下方日期标题与网格行会叠在首页区块上。
  useLayoutEffect(() => {
    virtualizer.measure()
    const homeEl = scrollRef.current?.querySelector('[data-index="0"]')
    if (homeEl instanceof HTMLElement) virtualizer.measureElement(homeEl)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [columns, L.gap, L.pad, L.header, cell, virtualizer])

  const virtualItems = virtualizer.getVirtualItems()
  const lastIndex = virtualItems.length > 0 ? virtualItems[virtualItems.length - 1].index : -1

  useEffect(() => {
    if (hasMore && !loadingMore && lastIndex >= rows.length - 3) loadMore()
  }, [hasMore, loadingMore, lastIndex, rows.length, loadMore])

  // ---- 锚点定位：等首页区块和数据都稳定后，把时间轴滚到锚点那天（锚点是本页第一条，紧跟在它的日期标题后面）----
  const didScrollRef = useRef(false)
  useEffect(() => {
    didScrollRef.current = false
  }, [anchor])
  useEffect(() => {
    if (!anchor || initialLoading || didScrollRef.current) return
    const hasTarget = rows.some(
      (r) =>
        r.type === 'grid' &&
        r.cells.some((c) => c.item.type === 'media' && c.item.id === anchor),
    )
    if (!hasTarget) {
      if (!hasMore) didScrollRef.current = true // 找不到（比如已被删除）
      return
    }
    if (!overview) return // 等首页顶部区块撑开、高度稳定再滚
    const timer = window.setTimeout(() => {
      const scroller = scrollRef.current
      if (!scroller) return
      const homeEl = scroller.querySelector('[data-index="0"]')
      const homeH = homeEl ? homeEl.getBoundingClientRect().height : 0
      scroller.scrollTo({ top: homeH })
      didScrollRef.current = true
    }, 80)
    return () => window.clearTimeout(timer)
  }, [anchor, initialLoading, rows, hasMore, overview])

  const todayLabel = overview?.today.mode === 'recent' ? '最近' : '今天'
  const compactLabel = COMPACT_OPTIONS.find((o) => o.id === compactLevel)?.label ?? '大图'

  return (
    <>
      <div className={`timeline${isCompact ? ' timeline--compact' : ''}`}>
        <header className="topbar topbar--home">
          <Link to="/" className="topbar__brand" aria-label="拾光首页">
            <BrandMark size={24} className="topbar__mark" />
            <span>拾光</span>
          </Link>
          <nav className="desk-nav" aria-label="浏览导航">
            <button
              type="button"
              className={`desk-nav__item ${!parsedDate ? 'is-active' : ''}`}
              onClick={() => scrollRef.current?.scrollTo({ top: 0, behavior: 'smooth' })}
            >
              {todayLabel}
            </button>
            <Link to="/family" className="desk-nav__item">
              家庭
            </Link>
            <Link to="/tv" className="desk-nav__item">
              电视
            </Link>
          </nav>
          <div className="topbar__spacer" />
          <div className="topbar__actions">
            <button
              type="button"
              className={`topnav__item topbar__desktop-only ${parsedDate ? 'is-active' : ''}`}
              onClick={() => (parsedDate ? clearJump() : setArchiveOpen((v) => !v))}
              title={parsedDate ? '回到最新' : '按年月跳转'}
              aria-label={parsedDate ? '回到最新' : '按年月跳转'}
            >
              <CalendarDays size={16} strokeWidth={1.7} />
              <span className="topnav__label">{parsedDate ? `${anchorLabel} ×` : '跳转'}</span>
            </button>
            <button
              type="button"
              className="topnav__item topnav__search"
              onClick={() => setSearchOpen(true)}
              title="搜索（/ 或 ⌘K）"
              aria-label="搜索"
            >
              <Search size={16} strokeWidth={1.8} />
              <span className="topnav__label">搜索</span>
              <kbd className="topnav__kbd">⌘K</kbd>
            </button>
            <div className="topbar__density topbar__desktop-only" ref={densityRef}>
              <button
                type="button"
                className={`topnav__item topnav__icon-only ${densityOpen ? 'is-active' : ''}`}
                onClick={() => (width < 560 ? toggleMobileCols() : setDensityOpen((v) => !v))}
                title={
                  width < 560
                    ? mobileCols === 3
                      ? '切换为 2 列大图'
                      : '切换为 3 列紧凑'
                    : isCompact
                      ? `网格布局：紧凑相册 · ${compactLabel}（每行 ${columns} 张）`
                      : `网格密度：${DENSITY_OPTIONS.find((o) => o.id === density)?.label ?? '舒适'}`
                }
                aria-label="网格布局"
                aria-haspopup={width >= 560 ? 'menu' : undefined}
                aria-expanded={width >= 560 ? densityOpen : undefined}
              >
                {width < 560 ? (
                  mobileCols === 3 ? (
                    <Grid2x2 size={17} strokeWidth={1.8} />
                  ) : (
                    <Grid3x3 size={17} strokeWidth={1.8} />
                  )
                ) : isCompact || density === 'dense' || density === 'compact' ? (
                  <Grid3x3 size={17} strokeWidth={1.8} />
                ) : density === 'spacious' ? (
                  <LayoutGrid size={17} strokeWidth={1.8} />
                ) : (
                  <Grid2x2 size={17} strokeWidth={1.8} />
                )}
              </button>
              {densityOpen && width >= 560 && (
                <div className="density-pop" role="group" aria-label="网格布局">
                  <div className="density-pop__title">显示样式</div>
                  <div className="segmented segmented--sm density-pop__styles" role="group" aria-label="显示样式">
                    {GRID_STYLE_OPTIONS.map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        className={`segmented__item ${gridStyle === opt.id ? 'is-active' : ''}`}
                        onClick={() => chooseGridStyle(opt.id)}
                        aria-pressed={gridStyle === opt.id}
                        title={opt.hint}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                  <div className="density-pop__title density-pop__title--row">
                    <span>{isCompact ? '缩略图大小' : '网格密度'}</span>
                    {isCompact && <span className="density-pop__meta">每行 {columns} 张</span>}
                  </div>
                  {isCompact
                    ? COMPACT_OPTIONS.map((opt) => {
                        const cols = compactColumns(width, opt.id)
                        return (
                          <button
                            key={opt.id}
                            type="button"
                            role="menuitemradio"
                            aria-checked={compactLevel === opt.id}
                            className={`density-option ${compactLevel === opt.id ? 'is-active' : ''}`}
                            onClick={() => chooseCompactLevel(opt.id)}
                          >
                            <span
                              className={`density-option__preview density-option__preview--album-${opt.id}`}
                              aria-hidden="true"
                            >
                              {Array.from({ length: COMPACT_PREVIEW_COLS[opt.id] * 3 }, (_, i) => (
                                <i key={i} />
                              ))}
                            </span>
                            <span className="density-option__text">
                              <span className="density-option__label">{opt.label}</span>
                              <span className="density-option__hint">
                                每行 {cols} 张 · {opt.hint}
                              </span>
                            </span>
                            {compactLevel === opt.id && (
                              <Check size={16} strokeWidth={2.2} className="density-option__check" aria-hidden="true" />
                            )}
                          </button>
                        )
                      })
                    : DENSITY_OPTIONS.map((opt) => (
                        <button
                          key={opt.id}
                          type="button"
                          role="menuitemradio"
                          aria-checked={density === opt.id}
                          className={`density-option ${density === opt.id ? 'is-active' : ''}`}
                          onClick={() => chooseDensity(opt.id)}
                        >
                          <span
                            className={`density-option__preview density-option__preview--${opt.id}`}
                            aria-hidden="true"
                          >
                            {Array.from({ length: opt.cells }, (_, i) => (
                              <i key={i} />
                            ))}
                          </span>
                          <span className="density-option__text">
                            <span className="density-option__label">{opt.label}</span>
                            <span className="density-option__hint">{opt.hint}</span>
                          </span>
                          {density === opt.id && (
                            <Check size={16} strokeWidth={2.2} className="density-option__check" aria-hidden="true" />
                          )}
                        </button>
                      ))}
                </div>
              )}
            </div>
            <button
              type="button"
              className="topnav__item topnav__icon-only topbar__desktop-only"
              onClick={() => setDirection(direction === 'desc' ? 'asc' : 'desc')}
              title="切换排序方向"
              aria-label={direction === 'desc' ? '最新在前' : '最早在前'}
            >
              {direction === 'desc' ? (
                <ArrowDownWideNarrow size={17} strokeWidth={1.8} />
              ) : (
                <ArrowUpNarrowWide size={17} strokeWidth={1.8} />
              )}
            </button>
            <DisplaySettingsButton className="topbar__desktop-only" />
            <Link to="/upload" className="btn btn--primary topnav__upload topbar__desktop-only">
              <Upload size={16} strokeWidth={2} />
              <span>上传</span>
            </Link>
            <button
              type="button"
              className="topnav__item topnav__icon-only topbar__mobile-only"
              onClick={() => setToolsOpen(true)}
              title="更多工具"
              aria-label="更多工具"
            >
              <MoreHorizontal size={19} strokeWidth={1.9} />
            </button>
          </div>
        </header>

        {archiveOpen && (
          <ArchivePanel
            archive={archive}
            parsedDate={parsedDate}
            onJump={jumpTo}
            onClose={() => setArchiveOpen(false)}
            onReset={parsedDate ? clearJump : undefined}
          />
        )}

        <Sheet
          open={toolsOpen}
          onClose={() => setToolsOpen(false)}
          title="更多"
          subtitle="视图、排序与外观"
          className="mobile-tools"
        >
          <div className="display-settings__section">
            <button
              type="button"
              className="setting-row mobile-tools__jump"
              onClick={() => {
                setToolsOpen(false)
                setArchiveOpen(true)
              }}
            >
              <span className="setting-row__icon" aria-hidden="true">
                <CalendarDays size={19} strokeWidth={1.8} />
              </span>
              <span className="setting-row__text">
                <span className="setting-row__title">按年月跳转</span>
                <span className="setting-row__desc">
                  {parsedDate ? `当前：${anchorLabel}，点击切换` : '选择年月回到那段时光'}
                </span>
              </span>
              <ChevronRight className="setting-row__chevron" size={17} strokeWidth={1.8} aria-hidden="true" />
            </button>
          </div>

          <div className="display-settings__section">
            <div className="display-settings__label">显示样式</div>
            <div className="segmented" role="group" aria-label="显示样式">
              {GRID_STYLE_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  className={`segmented__item ${gridStyle === opt.id ? 'is-active' : ''}`}
                  onClick={() => chooseGridStyle(opt.id)}
                  aria-pressed={gridStyle === opt.id}
                >
                  {opt.id === 'compact' ? (
                    <Grid3x3 size={16} strokeWidth={1.8} />
                  ) : (
                    <Grid2x2 size={16} strokeWidth={1.8} />
                  )}
                  <span>{opt.label}</span>
                </button>
              ))}
            </div>
            <p className="display-settings__hint">
              {GRID_STYLE_OPTIONS.find((o) => o.id === gridStyle)?.hint}
            </p>
          </div>

          {isCompact ? (
            <div className="display-settings__section">
              <div className="display-settings__label">缩略图大小</div>
              <div className="segmented" role="group" aria-label="缩略图大小">
                {COMPACT_OPTIONS.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    className={`segmented__item ${compactLevel === opt.id ? 'is-active' : ''}`}
                    onClick={() => chooseCompactLevel(opt.id)}
                    aria-pressed={compactLevel === opt.id}
                  >
                    <span>{opt.label}</span>
                  </button>
                ))}
              </div>
              <p className="display-settings__hint">
                照片紧挨排列，当前每行 {columns} 张；照片多了选「小图」或「超小」找起来更快。
              </p>
            </div>
          ) : (
            <div className="display-settings__section">
              <div className="display-settings__label">网格布局</div>
              <div className="segmented" role="group" aria-label="每行缩略图数量">
                <button
                  type="button"
                  className={`segmented__item ${mobileCols === 2 ? 'is-active' : ''}`}
                  onClick={() => chooseMobileCols(2)}
                  aria-pressed={mobileCols === 2}
                >
                  <Grid2x2 size={16} strokeWidth={1.8} />
                  <span>2 列大图</span>
                </button>
                <button
                  type="button"
                  className={`segmented__item ${mobileCols === 3 ? 'is-active' : ''}`}
                  onClick={() => chooseMobileCols(3)}
                  aria-pressed={mobileCols === 3}
                >
                  <Grid3x3 size={16} strokeWidth={1.8} />
                  <span>3 列紧凑</span>
                </button>
              </div>
            </div>
          )}

          <div className="display-settings__section">
            <div className="display-settings__label">排序方向</div>
            <div className="segmented" role="group" aria-label="排序方向">
              <button
                type="button"
                className={`segmented__item ${direction === 'desc' ? 'is-active' : ''}`}
                onClick={() => setDirection('desc')}
                aria-pressed={direction === 'desc'}
              >
                <ArrowDownWideNarrow size={16} strokeWidth={1.8} />
                <span>最新在前</span>
              </button>
              <button
                type="button"
                className={`segmented__item ${direction === 'asc' ? 'is-active' : ''}`}
                onClick={() => setDirection('asc')}
                aria-pressed={direction === 'asc'}
              >
                <ArrowUpNarrowWide size={16} strokeWidth={1.8} />
                <span>最早在前</span>
              </button>
            </div>
          </div>

          <DisplaySettingsContent />
        </Sheet>

        {freshCount > 0 && (
          <button type="button" className="new-media-pill glass" onClick={refreshNew}>
            有新照片 {freshCount} 张 · 点击刷新
          </button>
        )}

        <div
          className="timeline__scroll"
          id="main-content"
          ref={scrollRef}
          onTouchStart={onTouchStart}
          onTouchMove={onTouchMove}
          onTouchEnd={onTouchEnd}
        >
          {pull > 0 && (
            <div
              className={`pull-refresh ${pull > 54 ? 'is-ready' : ''}`}
              style={{ height: pull, opacity: Math.min(1, pull / 40) }}
              role="status"
            >
              {pull > 54 ? '松开刷新' : '下拉刷新'}
            </div>
          )}
          {initialLoading ? (
            <div className="state">正在加载…</div>
          ) : error && items.length === 0 ? (
            <div className="state state--error">加载失败：{error}</div>
          ) : items.length === 0 ? (
            <div className="state state--empty">
              媒体目录里还没有照片或视频
              <Link to="/upload" className="btn btn--primary state__cta">
                <Upload size={16} />
                上传第一张
              </Link>
            </div>
          ) : (
            <div style={{ height: virtualizer.getTotalSize(), position: 'relative' }}>
              {virtualItems.map((vi) => {
                const row = rows[vi.index]
                const position = {
                  position: 'absolute' as const,
                  top: 0,
                  left: 0,
                  width: '100%',
                  transform: `translateY(${vi.start}px)`,
                }
                if (row.type === 'home') {
                  return (
                    <div
                      key={row.key}
                      data-index={vi.index}
                      ref={virtualizer.measureElement}
                      style={position}
                    >
                      <HomeSections overview={overview} />
                    </div>
                  )
                }
                return (
                  <div
                    key={row.key}
                    data-index={vi.index}
                    style={{ ...position, height: rowHeight(row), padding: `0 ${L.pad}px` }}
                  >
                    {row.type === 'header' ? (
                      <div className="day-header" style={{ height: L.header }}>
                        <span>{row.label}</span>
                      </div>
                    ) : (
                      <div
                        className={`grid-row${isCompact ? ' grid-row--compact' : ''}`}
                        style={{
                          gridTemplateColumns: `repeat(${columns}, ${cell}px)`,
                          gap: L.gap,
                          height: cell,
                        }}
                      >
                        {row.cells.map(({ item, span }) =>
                          item.type === 'media' ? (
                            <MediaCard
                              key={`m-${item.id}`}
                              item={item}
                              highlight={item.id === anchor}
                              selectionMode={selectionMode}
                              selected={selectedIds.has(item.id)}
                              onToggleSelect={toggleSelect}
                              onEnterSelect={enterSelect}
                            />
                          ) : (
                            <div
                              key={`p-${item.id}`}
                              className="grid-span"
                              style={{ gridColumn: `span ${span}` }}
                            >
                              <PostTile post={item} />
                            </div>
                          ),
                        )}
                      </div>
                    )}
                  </div>
                )
              })}
            </div>
          )}

          {loadingMore && <div className="state state--small">加载更多…</div>}
          {error && items.length > 0 && (
            <div className="state state--small state--error">加载失败：{error}</div>
          )}
          {!initialLoading && !hasMore && items.length > 0 && (
            <div className="state state--small">已经到底啦</div>
          )}
        </div>
      </div>

      {selectionMode && (
        <div className="select-bar glass" role="toolbar" aria-label="多选操作">
          <button type="button" className="select-bar__cancel" onClick={exitSelect} aria-label="退出多选">
            <X size={18} strokeWidth={2} />
          </button>
          <span className="select-bar__count">
            <Check size={15} strokeWidth={2.5} />
            已选 {selectedIds.size} 张
          </span>
          <div className="select-bar__actions">
            <button type="button" className="select-bar__btn" onClick={() => void batchPick()}>
              <Bookmark size={17} strokeWidth={1.8} />
              <span>片单</span>
            </button>
            <button type="button" className="select-bar__btn" onClick={batchDownload}>
              <Download size={17} strokeWidth={1.8} />
              <span>下载</span>
            </button>
            <button
              type="button"
              className="select-bar__btn select-bar__btn--danger"
              onClick={() => void batchHide()}
            >
              <EyeOff size={17} strokeWidth={1.8} />
              <span>隐藏</span>
            </button>
          </div>
        </div>
      )}

      <SearchOverlay open={searchOpen} onClose={() => setSearchOpen(false)} />
    </>
  )
}
