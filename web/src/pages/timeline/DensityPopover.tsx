// 桌面端「网格布局」弹层：选显示样式（卡片画廊 / 紧凑相册）+ 对应档位。
//
// 纯展示组件：不持有自己的状态，当前值（gridStyle / density / compactLevel）
// 和改值回调都由父组件 Timeline 传入——数据流是单向的 React 典型写法。
import { Check } from 'lucide-react'
import { compactColumns, type CompactLevel, type GridDensity, type GridStyle } from './layout'
import {
  COMPACT_OPTIONS,
  COMPACT_PREVIEW_COLS,
  DENSITY_OPTIONS,
  GRID_STYLE_OPTIONS,
} from './preferences'

interface DensityPopoverProps {
  /** 视口宽度：紧凑相册的每行列数按屏宽计算，提示文案里要显示「每行 N 张」 */
  width: number
  gridStyle: GridStyle
  density: GridDensity
  compactLevel: CompactLevel
  /** 当前实际列数（由父组件按屏宽算好） */
  columns: number
  onChooseGridStyle: (next: GridStyle) => void
  onChooseDensity: (next: GridDensity) => void
  onChooseCompactLevel: (next: CompactLevel) => void
}

export function DensityPopover({
  width,
  gridStyle,
  density,
  compactLevel,
  columns,
  onChooseGridStyle,
  onChooseDensity,
  onChooseCompactLevel,
}: DensityPopoverProps) {
  const isCompact = gridStyle === 'compact'

  return (
    <div className="density-pop" role="group" aria-label="网格布局">
      <div className="density-pop__title">显示样式</div>
      <div
        className="segmented segmented--sm density-pop__styles"
        role="group"
        aria-label="显示样式"
      >
        {GRID_STYLE_OPTIONS.map((opt) => (
          <button
            key={opt.id}
            type="button"
            className={`segmented__item ${gridStyle === opt.id ? 'is-active' : ''}`}
            onClick={() => onChooseGridStyle(opt.id)}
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
                onClick={() => onChooseCompactLevel(opt.id)}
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
                  <Check
                    size={16}
                    strokeWidth={2.2}
                    className="density-option__check"
                    aria-hidden="true"
                  />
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
              onClick={() => onChooseDensity(opt.id)}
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
                <Check
                  size={16}
                  strokeWidth={2.2}
                  className="density-option__check"
                  aria-hidden="true"
                />
              )}
            </button>
          ))}
    </div>
  )
}
