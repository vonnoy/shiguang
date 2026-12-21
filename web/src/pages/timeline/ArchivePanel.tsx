import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import { createPortal } from 'react-dom'
import { CalendarDays, Sparkles } from 'lucide-react'
import { CloseButton } from '../../components/IconButtons'
import { useDialogFocus } from '../../components/ui/useDialogFocus'
import type { ArchiveYear } from '../../api/types'

interface Props {
  archive: ArchiveYear[] | null
  parsedDate: string | null
  onJump: (year: number, month: string) => void
  onClose: () => void
  /** 当前正在看某个月时，提供「回到最新」快捷操作 */
  onReset?: () => void
}

const MONTHS = Array.from({ length: 12 }, (_, i) => String(i + 1).padStart(2, '0'))

/**
 * 顶部“按年月跳转”浮层：
 * - 顶部年份轨道：点年份平滑滚动到对应区块，滚动时自动高亮当前年份
 * - 每个年份左侧大号年份 + 总数，右侧 12 个月格：月份 / 张数 / 底部密度条（越长照片越多）
 * - 当前选中的月份用琥珀渐变高亮；没有照片的月份保持禁用只读
 * - 打开时自动滚到当前选中的年月；加载中显示骨架屏
 */
export function ArchivePanel({ archive, parsedDate, onJump, onClose, onReset }: Props) {
  const panelRef = useDialogFocus<HTMLDivElement>(true)
  const scrollRef = useRef<HTMLDivElement>(null)
  const sectionRefs = useRef(new Map<number, HTMLElement>())
  const [activeYear, setActiveYear] = useState<number | null>(null)
  // 只有用户亲自滚动 / 触摸后才让滚动监听接管年份高亮：
  // 程序定位（打开时定位到当前年月、点年份轨道平滑滚动）期间保持被选中的年份高亮。
  const spyEnabledRef = useRef(false)

  useEffect(() => {
    const container = scrollRef.current
    if (!container) return
    const enable = () => {
      spyEnabledRef.current = true
    }
    container.addEventListener('wheel', enable, { passive: true })
    container.addEventListener('touchstart', enable, { passive: true })
    container.addEventListener('pointerdown', enable, { passive: true })
    return () => {
      container.removeEventListener('wheel', enable)
      container.removeEventListener('touchstart', enable)
      container.removeEventListener('pointerdown', enable)
    }
  }, [])

  const loaded = archive !== null && archive.length > 0
  const totalCount = useMemo(
    () => (archive ?? []).reduce((sum, y) => sum + y.count, 0),
    [archive],
  )
  const activeLabel = parsedDate
    ? `${parsedDate.slice(0, 4)} 年 ${Number(parsedDate.slice(5, 7))} 月`
    : null

  // 数据到达后：定位到当前选中的年份 / 月份；没有选中就停在最新一年
  useEffect(() => {
    if (!archive || archive.length === 0) return
    const parsedYear = parsedDate ? Number(parsedDate.slice(0, 4)) : null
    const initialYear =
      parsedYear && archive.some((y) => y.year === parsedYear) ? parsedYear : archive[0].year
    setActiveYear(initialYear)
    spyEnabledRef.current = false
    if (!parsedDate) return
    // 把当前选中的年份区块滚到顶部（整块 12 个月都在视野内），年份轨道高亮与滚动位置保持一致
    const timer = window.setTimeout(() => {
      const container = scrollRef.current
      const el = sectionRefs.current.get(initialYear)
      if (!container || !el) return
      container.scrollTo({ top: Math.max(0, el.offsetTop - 4), behavior: 'instant' })
    }, 60)
    return () => window.clearTimeout(timer)
  }, [archive, parsedDate])

  // 用户滚动时让年份轨道跟随：高亮当前占据视口面积最大的年份（并列时取较新的年份）
  const handleScroll = () => {
    const container = scrollRef.current
    if (!container || !archive || archive.length === 0 || !spyEnabledRef.current) return
    const top = container.scrollTop
    const bottom = top + container.clientHeight
    let current = archive[0].year
    let bestVisible = -1
    for (const y of archive) {
      const el = sectionRefs.current.get(y.year)
      if (!el) continue
      const start = el.offsetTop
      const visible = Math.min(bottom, start + el.offsetHeight) - Math.max(top, start)
      if (visible > bestVisible + 1) {
        bestVisible = visible
        current = y.year
      }
    }
    setActiveYear((prev) => (prev === current ? prev : current))
  }

  const jumpToYear = (year: number) => {
    spyEnabledRef.current = false
    setActiveYear(year)
    const container = scrollRef.current
    const el = sectionRefs.current.get(year)
    if (!container || !el) return
    container.scrollTo({ top: Math.max(0, el.offsetTop - 4), behavior: 'smooth' })
  }

  const resetToLatest = () => {
    onReset?.()
    onClose()
  }

  // 用 Portal 挂到 body：.timeline 有自己的堆叠上下文（z-index: 1），
  // 留在里面会被手机底部 Tab 栏（z-index: 80）盖住。
  return createPortal(
    <div className="archive-mask" onClick={onClose}>
      <div
        ref={panelRef}
        tabIndex={-1}
        className="archive-panel"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="按年月跳转"
      >
        <header className="archive-head">
          <div className="archive-head__main">
            <span className="archive-head__icon" aria-hidden="true">
              <CalendarDays size={18} strokeWidth={1.9} />
            </span>
            <div className="archive-head__text">
              <h2 className="archive-head__title">按年月跳转</h2>
              <p className="archive-head__sub">
                {archive === null
                  ? '正在整理时光…'
                  : loaded
                    ? activeLabel
                      ? `当前：${activeLabel} · 共 ${totalCount.toLocaleString()} 张`
                      : `${totalCount.toLocaleString()} 张回忆 · 跨越 ${archive.length} 年`
                    : '还没有可跳转的时光'}
              </p>
            </div>
          </div>
          <CloseButton onClick={onClose} label="关闭年月跳转" />
        </header>

        {loaded && archive.length > 1 && (
          <nav className="archive-rail" aria-label="年份">
            {archive.map((y) => (
              <button
                key={y.year}
                type="button"
                className={`archive-rail__item ${activeYear === y.year ? 'is-active' : ''}`}
                aria-current={activeYear === y.year ? 'true' : undefined}
                onClick={() => jumpToYear(y.year)}
              >
                <span className="archive-rail__year">{y.year}</span>
                <span className="archive-rail__count">{y.count.toLocaleString()}</span>
              </button>
            ))}
          </nav>
        )}

        <div className="archive-scroll" ref={scrollRef} onScroll={handleScroll}>
          {archive === null ? (
            <ArchiveSkeleton />
          ) : archive.length === 0 ? (
            <div className="archive-empty">
              <span className="archive-empty__icon" aria-hidden="true">
                <Sparkles size={20} strokeWidth={1.7} />
              </span>
              <div className="archive-empty__title">还没有可跳转的时光</div>
              <p className="archive-empty__desc">
                等第一张照片或视频入库后，就能按年月回到那一天
              </p>
            </div>
          ) : (
            archive.map((y, idx) => {
              const maxCount = Math.max(1, ...y.months.map((m) => m.count))
              return (
                <section
                  key={y.year}
                  ref={(el) => {
                    if (el) sectionRefs.current.set(y.year, el)
                    else sectionRefs.current.delete(y.year)
                  }}
                  className="archive-block"
                  style={{ '--i': idx } as CSSProperties}
                  aria-labelledby={`archive-year-${y.year}`}
                >
                  <div className="archive-block__aside">
                    <div className="archive-block__year" id={`archive-year-${y.year}`}>
                      {y.year}
                      <span>年</span>
                    </div>
                    <div className="archive-block__meta">{y.count.toLocaleString()} 张</div>
                  </div>
                  <div className="archive-months" role="group" aria-label={`${y.year} 年`}>
                    {MONTHS.map((mm) => {
                      const m = y.months.find((x) => x.month === mm)
                      const key = `${y.year}-${mm}`
                      const active = parsedDate === key
                      // 密度条：同一年内按最大月归一化，最少留 10% 让少量照片也可见
                      const pct = m ? Math.max(10, Math.round((m.count / maxCount) * 100)) : 0
                      return (
                        <button
                          key={mm}
                          type="button"
                          className={`archive-month ${m ? 'has-items' : ''} ${active ? 'is-active' : ''}`}
                          data-month={key}
                          disabled={!m}
                          aria-current={active ? 'date' : undefined}
                          aria-label={
                            m
                              ? `${y.year} 年 ${Number(mm)} 月，${m.count} 张`
                              : `${y.year} 年 ${Number(mm)} 月，没有照片`
                          }
                          onClick={() => m && onJump(y.year, mm)}
                        >
                          <span className="archive-month__label">
                            {Number(mm)}
                            <span>月</span>
                          </span>
                          <span className="archive-month__count">
                            {m ? m.count.toLocaleString() : '—'}
                            {m && <i>张</i>}
                          </span>
                          <span className="archive-month__bar" aria-hidden="true">
                            <i style={{ width: `${pct}%` }} />
                          </span>
                        </button>
                      )
                    })}
                  </div>
                </section>
              )
            })
          )}
        </div>

        <footer className="archive-foot">
          <span className="archive-foot__tip archive-foot__tip--legend">
            <span className="archive-legend" aria-hidden="true">
              <i />
              <i />
              <i />
            </span>
            色条越长，那个月留下的照片越多
          </span>
          <span className="archive-foot__right">
            {onReset && (
              <button type="button" className="archive-foot__reset" onClick={resetToLatest}>
                回到最新
              </button>
            )}
            <span className="archive-foot__tip archive-foot__tip--esc">
              <kbd>Esc</kbd> 关闭
            </span>
          </span>
        </footer>
      </div>
    </div>,
    document.body,
  )
}

/** 加载中的骨架屏：两个年份区块 + 12 格占位，和真实布局同构，避免打开时跳动。 */
function ArchiveSkeleton() {
  return (
    <div className="archive-skeleton" aria-hidden="true">
      {[0, 1].map((row) => (
        <div key={row} className="archive-skeleton__block">
          <div className="archive-skeleton__aside">
            <span className="sk-line" style={{ width: 72, height: 26 }} />
            <span className="sk-line" style={{ width: 44, height: 12 }} />
          </div>
          <div className="archive-skeleton__grid">
            {Array.from({ length: 12 }, (_, i) => (
              <span key={i} className="sk-cell" />
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}
