import { CalendarDays } from 'lucide-react'
import { CloseButton } from '../../components/IconButtons'
import { useDialogFocus } from '../../components/ui/useDialogFocus'
import type { ArchiveYear } from '../../api/types'

interface Props {
  archive: ArchiveYear[] | null
  parsedDate: string | null
  onJump: (year: number, month: string) => void
  onClose: () => void
}

/** 顶部“按年月跳转”浮层：12 个月格，有内容的月份可点。 */
export function ArchivePanel({ archive, parsedDate, onJump, onClose }: Props) {
  const panelRef = useDialogFocus<HTMLDivElement>(true)
  return (
    <div className="archive-mask" onClick={() => onClose()}>
      <div
        ref={panelRef}
        tabIndex={-1}
        className="archive-panel"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="按年月跳转"
      >
        <div className="archive-panel__head">
          <div className="archive-panel__title">
            <span className="archive-panel__icon" aria-hidden="true">
              <CalendarDays size={18} strokeWidth={1.8} />
            </span>
            <div>
              <div className="archive-panel__heading">按年月跳转</div>
              <div className="archive-panel__sub">选择想回到的那段时光</div>
            </div>
          </div>
          <CloseButton onClick={() => onClose()} label="关闭年月跳转" />
        </div>
        {archive === null ? (
          <div className="archive-panel__state">
            <span className="search-state__spinner" aria-hidden="true" />
            加载中…
          </div>
        ) : archive.length === 0 ? (
          <div className="archive-panel__state">还没有照片</div>
        ) : (
          <div className="archive-panel__body">
            {archive.map((y) => (
              <div key={y.year} className="archive-year">
                <div className="archive-year__head">
                  <div className="archive-year__label">
                    {y.year}
                    <span>年</span>
                  </div>
                  <span className="archive-year__count">{y.count} 张</span>
                </div>
                <div className="archive-year__months">
                  {Array.from({ length: 12 }, (_, i) => String(i + 1).padStart(2, '0')).map((mm) => {
                    const m = y.months.find((x) => x.month === mm)
                    const active = parsedDate === `${y.year}-${mm}`
                    return (
                      <button
                        key={mm}
                        type="button"
                        className={`archive-month ${m ? 'has-items' : ''} ${active ? 'is-active' : ''}`}
                        disabled={!m}
                        onClick={() => onJump(y.year, mm)}
                      >
                        <span className="archive-month__label">{Number(mm)}月</span>
                        {m && <small>{m.count}</small>}
                      </button>
                    )
                  })}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}
