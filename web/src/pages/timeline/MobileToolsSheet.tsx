// 手机端「更多工具」底部抽屉：按年月跳转入口 + 显示样式 / 缩略图大小 / 列数 / 排序方向 + 外观设置。
//
// 与桌面端 DensityPopover 一样是受控展示组件：所有当前值和改值回调由 Timeline 传入。
// 抽屉的开关（open / onClose）由父组件管理，这里只负责渲染内容。
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  CalendarDays,
  ChevronRight,
  Grid2x2,
  Grid3x3,
} from 'lucide-react'
import { DisplaySettingsContent } from '../../components/DisplaySettings'
import { Sheet } from '../../components/ui/Sheet'
import type { Direction } from '../../hooks/useInfiniteFeed'
import type { CompactLevel, GridStyle } from './layout'
import {
  COMPACT_OPTIONS,
  GRID_STYLE_OPTIONS,
  type MobileCols,
} from './preferences'

interface MobileToolsSheetProps {
  open: boolean
  onClose: () => void
  /** 当前是否处于「按年月跳转」视图（URL 里带 ?date=YYYY-MM） */
  parsedDate: string | null
  /** 例如「2025年3月」，用于跳转入口的副标题 */
  anchorLabel: string
  gridStyle: GridStyle
  compactLevel: CompactLevel
  mobileCols: MobileCols
  /** 当前实际每行列数（紧凑相册下用于提示「当前每行 N 张」） */
  columns: number
  direction: Direction
  /** 点击「按年月跳转」：父组件先关掉本抽屉，再打开年月面板 */
  onOpenArchive: () => void
  onChooseGridStyle: (next: GridStyle) => void
  onChooseCompactLevel: (next: CompactLevel) => void
  onChooseMobileCols: (next: MobileCols) => void
  onSetDirection: (next: Direction) => void
}

export function MobileToolsSheet({
  open,
  onClose,
  parsedDate,
  anchorLabel,
  gridStyle,
  compactLevel,
  mobileCols,
  columns,
  direction,
  onOpenArchive,
  onChooseGridStyle,
  onChooseCompactLevel,
  onChooseMobileCols,
  onSetDirection,
}: MobileToolsSheetProps) {
  const isCompact = gridStyle === 'compact'

  return (
    <Sheet
      open={open}
      onClose={onClose}
      title="更多"
      subtitle="视图、排序与外观"
      className="mobile-tools"
    >
      <div className="display-settings__section">
        <button type="button" className="setting-row mobile-tools__jump" onClick={onOpenArchive}>
          <span className="setting-row__icon" aria-hidden="true">
            <CalendarDays size={19} strokeWidth={1.8} />
          </span>
          <span className="setting-row__text">
            <span className="setting-row__title">按年月跳转</span>
            <span className="setting-row__desc">
              {parsedDate ? `当前：${anchorLabel}，点击切换` : '选择年月回到那段时光'}
            </span>
          </span>
          <ChevronRight
            className="setting-row__chevron"
            size={17}
            strokeWidth={1.8}
            aria-hidden="true"
          />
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
              onClick={() => onChooseGridStyle(opt.id)}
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
                onClick={() => onChooseCompactLevel(opt.id)}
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
              onClick={() => onChooseMobileCols(2)}
              aria-pressed={mobileCols === 2}
            >
              <Grid2x2 size={16} strokeWidth={1.8} />
              <span>2 列大图</span>
            </button>
            <button
              type="button"
              className={`segmented__item ${mobileCols === 3 ? 'is-active' : ''}`}
              onClick={() => onChooseMobileCols(3)}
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
            onClick={() => onSetDirection('desc')}
            aria-pressed={direction === 'desc'}
          >
            <ArrowDownWideNarrow size={16} strokeWidth={1.8} />
            <span>最新在前</span>
          </button>
          <button
            type="button"
            className={`segmented__item ${direction === 'asc' ? 'is-active' : ''}`}
            onClick={() => onSetDirection('asc')}
            aria-pressed={direction === 'asc'}
          >
            <ArrowUpNarrowWide size={16} strokeWidth={1.8} />
            <span>最早在前</span>
          </button>
        </div>
      </div>

      <DisplaySettingsContent />
    </Sheet>
  )
}
