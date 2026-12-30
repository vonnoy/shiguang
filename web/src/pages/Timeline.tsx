// 首页时间轴：混合流（媒体 + 帖子）+ 首页聚合 + 虚拟滚动 + 多选/隐藏 + 年月跳转 + 搜索。
//
// 为了好读，这个组件按「关注点」拆成了几个同目录的小模块：
//   - timeline/layout.ts            纯布局计算：屏幕宽度 → 列数 / 格子尺寸 / 虚拟滚动行切分（有单测）
//   - timeline/preferences.ts       视图偏好：localStorage 读写 + 选项文案（密度 / 样式 / 挡位）
//   - timeline/DensityPopover.tsx   桌面端「网格布局」弹层（受控展示组件）
//   - timeline/MobileToolsSheet.tsx 手机端「更多工具」抽屉（受控展示组件）
//   - timeline/useMediaSelection.ts 多选与批量操作（自定义 Hook）
//   - timeline/usePullToRefresh.ts  手机下拉刷新手势（自定义 Hook）
//   - timeline/ArchivePanel.tsx     年月跳转面板
//
// 本文件只保留「编排」：读 URL 参数 → 拉数据 → 算布局 → 组装 JSX。

import { useVirtualizer, type VirtualItem, type Virtualizer } from '@tanstack/react-virtual'
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  Bookmark,
  CalendarDays,
  Check,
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
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { discoverApi } from '../api/discover'
import type { ArchiveYear } from '../api/types'
import { BrandMark } from '../components/BrandMark'
import { DisplaySettingsButton } from '../components/DisplaySettings'
import { useHide } from '../components/HideProvider'
import { HomeSections } from '../components/HomeSections'
import { MediaCard } from '../components/MediaCard'
import { PostTile } from '../components/PostTile'
import { SearchOverlay } from '../components/SearchOverlay'
import { useToast } from '../components/ui/Toast'
import { useHome } from '../hooks/useHome'
import { useInfiniteFeed } from '../hooks/useInfiniteFeed'
import { useScrollRestoration } from '../hooks/useScrollRestoration'
import { ArchivePanel } from './timeline/ArchivePanel'
import { DensityPopover } from './timeline/DensityPopover'
import {
  buildRows,
  type CompactLevel,
  compactColumns,
  compactLayout,
  densityLayout,
  type GridDensity,
  type GridStyle,
  HOME_ESTIMATE,
  layoutFor,
  type Row,
} from './timeline/layout'
import { MobileToolsSheet } from './timeline/MobileToolsSheet'
import {
  COMPACT_OPTIONS,
  DENSITY_OPTIONS,
  readCompactLevel,
  readDensity,
  readGridStyle,
  readMobileCols,
  saveCompactLevel,
  saveDensity,
  saveGridStyle,
  saveMobileCols,
} from './timeline/preferences'
import { useMediaSelection } from './timeline/useMediaSelection'
import { PULL_READY_PX, usePullToRefresh } from './timeline/usePullToRefresh'

// 「视图偏好」的键名、选项表与读写函数都在 ./timeline/preferences.ts，
// 「布局计算」在 ./timeline/layout.ts；这里的组件只负责把它们串起来。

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
  const L = isCompact ? compactLayout(baseL) : width >= 560 ? densityLayout(baseL, density) : baseL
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

  // 改偏好 = 更新 state（立即重渲染）+ 写 localStorage（刷新后保持）；
  // 具体键名和容错都在 timeline/preferences.ts。
  const chooseMobileCols = (next: 2 | 3) => {
    setMobileCols(next)
    saveMobileCols(next)
  }
  const toggleMobileCols = () => chooseMobileCols(mobileCols === 3 ? 2 : 3)
  const chooseDensity = (next: GridDensity) => {
    setDensity(next)
    setDensityOpen(false)
    saveDensity(next)
  }
  const chooseGridStyle = (next: GridStyle) => {
    setGridStyle(next)
    saveGridStyle(next)
  }
  const chooseCompactLevel = (next: CompactLevel) => {
    setCompactLevel(next)
    saveCompactLevel(next)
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
  // 手势状态（按下位置 / 下拉距离 / 冷却）都封装在 usePullToRefresh 里，这里只提供刷新动作。
  const { pull, onTouchStart, onTouchMove, onTouchEnd } = usePullToRefresh({
    scrollRef,
    onRefresh: () => {
      if (overview) setIngestBase({ date: overview.today_date, count: overview.ingest.count })
      reloadFeed()
      reloadHome()
    },
  })

  // ---- 多选：选中集合 + 批量加片单 / 下载 / 隐藏（逻辑封装在 useMediaSelection）----
  const {
    selectionMode,
    selectedIds,
    enterSelect,
    toggleSelect,
    exitSelect,
    batchPick,
    batchDownload,
    batchHide,
  } = useMediaSelection({ items, reloadFeed, reloadHome, showToast })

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
  // 首页区块（index 0）永远在列表最顶部：它被 measureElement 重新测量出高度变化时
  // 不能触发 TanStack Virtual 的滚动补偿，否则缓存高度与真实高度不一致时
  // （估算/缓存为 0）会被误判为「整行在视口上方」而把滚动容器滚到底部。
  // 日期标题 / 网格行高度固定（估算即实际），其余行沿用默认规则：仅整行位于视口上方才补偿。
  // 说明：该回调是 Virtualizer 实例上的属性（不在 useVirtualizer 的 options 类型里）。
  virtualizer.shouldAdjustScrollPositionOnItemSizeChange = (
    item: VirtualItem,
    _delta: number,
    instance: Virtualizer<HTMLDivElement, Element>,
  ) => item.index !== 0 && item.start + item.size <= (instance.scrollOffset ?? 0)
  // 宽度/列数变化时重算行高；measure() 会清空已测量缓存，需立刻重新测量首页区块，
  // 否则其高度退回估算值，下方日期标题与网格行会叠在首页区块上。
  useLayoutEffect(() => {
    virtualizer.measure()
    const homeEl = scrollRef.current?.querySelector('[data-index="0"]')
    if (homeEl instanceof HTMLElement) virtualizer.measureElement(homeEl)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [columns, L.gap, L.pad, L.header, cell, virtualizer])

  // 首页区块内容变化（新入库横幅 / 今天照片数量 / 那年今日 / 合集）或列表重建后高度可能改变：
  // 主动重新测量第 0 行，避免下方日期标题与网格行叠在首页区块上（点击「有新照片」刷新时最明显）。
  useLayoutEffect(() => {
    const homeEl = scrollRef.current?.querySelector('[data-index="0"]')
    if (homeEl instanceof HTMLElement) virtualizer.measureElement(homeEl)
  }, [overview, initialLoading, virtualizer])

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
        r.type === 'grid' && r.cells.some((c) => c.item.type === 'media' && c.item.id === anchor),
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
                <DensityPopover
                  width={width}
                  gridStyle={gridStyle}
                  density={density}
                  compactLevel={compactLevel}
                  columns={columns}
                  onChooseGridStyle={chooseGridStyle}
                  onChooseDensity={chooseDensity}
                  onChooseCompactLevel={chooseCompactLevel}
                />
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

        <MobileToolsSheet
          open={toolsOpen}
          onClose={() => setToolsOpen(false)}
          parsedDate={parsedDate}
          anchorLabel={anchorLabel}
          gridStyle={gridStyle}
          compactLevel={compactLevel}
          mobileCols={mobileCols}
          columns={columns}
          direction={direction}
          onOpenArchive={() => {
            setToolsOpen(false)
            setArchiveOpen(true)
          }}
          onChooseGridStyle={chooseGridStyle}
          onChooseCompactLevel={chooseCompactLevel}
          onChooseMobileCols={chooseMobileCols}
          onSetDirection={setDirection}
        />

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
              className={`pull-refresh ${pull > PULL_READY_PX ? 'is-ready' : ''}`}
              style={{ height: pull, opacity: Math.min(1, pull / 40) }}
              role="status"
            >
              {pull > PULL_READY_PX ? '松开刷新' : '下拉刷新'}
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
                              thumbSizes={`${cell}px`}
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
          <button
            type="button"
            className="select-bar__cancel"
            onClick={exitSelect}
            aria-label="退出多选"
          >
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
