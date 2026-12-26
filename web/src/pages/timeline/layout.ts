// 时间轴布局常量与虚拟滚动行切分（纯函数，便于单测）。
import type { FeedItem } from '../../api/types'
import { dayKey, dayLabel } from '../../format'

/** 首页顶部区块还没加载完（或内容异步撑开）时的初始估算高度，实际高度由 measureElement 动态测量 */
export const HOME_ESTIMATE = 420

export type GridCell = { item: FeedItem; span: number }
export type Row =
  | { type: 'home'; key: string }
  | { type: 'header'; key: string; label: string }
  | { type: 'grid'; key: string; cells: GridCell[] }

/** 混合流每一项的"展示时间"：媒体用拍摄时间，帖子用 sort_ts（精选帖是周期刷新的有效时间） */
export function itemTs(item: FeedItem): number {
  return item.type === 'media' ? item.taken_at : item.sort_ts
}

/**
 * 按视口宽度给出一套布局尺寸，让手机（2 列小格）、平板、电脑、电视（大格少列）都舒服。
 */
export function layoutFor(width: number) {
  if (width >= 2000) return { pad: 24, gap: 10, minCell: 300, header: 56, minCols: 3 }
  if (width >= 1600) return { pad: 24, gap: 10, minCell: 250, header: 52, minCols: 3 }
  if (width >= 1000) return { pad: 16, gap: 8, minCell: 200, header: 46, minCols: 3 }
  if (width >= 560) return { pad: 16, gap: 8, minCell: 155, header: 44, minCols: 3 }
  return { pad: 12, gap: 6, minCell: 120, header: 42, minCols: 2 }
}

export type GridDensity = 'dense' | 'compact' | 'comfortable' | 'spacious'

/** 展示样式：card = 卡片画廊（留白圆角，现有样式）；compact = 紧凑相册（照片紧挨排列，类 iPhone 相册） */
export type GridStyle = 'card' | 'compact'

/** 紧凑相册的 4 个挡位：大图 / 标准 / 小图 / 超小 */
export type CompactLevel = 'large' | 'medium' | 'small' | 'tiny'

export const COMPACT_LEVELS: CompactLevel[] = ['large', 'medium', 'small', 'tiny']

/**
 * 紧凑相册每个挡位在不同屏宽下的每行列数。
 * 列数顺序对应屏宽：手机(<560) / 小平板(<1000) / 桌面(<1600) / 大屏(≥1600)。
 */
const COMPACT_COLUMNS: Record<CompactLevel, [number, number, number, number]> = {
  large: [3, 4, 6, 8],
  medium: [4, 5, 8, 10],
  small: [5, 6, 10, 12],
  tiny: [6, 8, 12, 15],
}

export function compactColumns(width: number, level: CompactLevel): number {
  const index = width >= 1600 ? 3 : width >= 1000 ? 2 : width >= 560 ? 1 : 0
  return COMPACT_COLUMNS[level][index]
}

/** 紧凑相册布局：去掉卡片间距与外圈留白，只保留 2px 细缝贴边排列 */
export function compactLayout(base: ReturnType<typeof layoutFor>): ReturnType<typeof layoutFor> {
  return { ...base, pad: 2, gap: 2 }
}

/** 网格密度档位：在基础布局上按比例调整单格最小宽度与间距 */
export function densityLayout(
  base: ReturnType<typeof layoutFor>,
  density: GridDensity,
): ReturnType<typeof layoutFor> {
  switch (density) {
    case 'dense':
      return { ...base, minCell: Math.round(base.minCell * 0.66), gap: 4 }
    case 'compact':
      return { ...base, minCell: Math.round(base.minCell * 0.78), gap: 6 }
    case 'spacious':
      return { ...base, minCell: Math.round(base.minCell * 1.35), gap: base.gap + 4 }
    case 'comfortable':
    default:
      return base
  }
}

/**
 * 把混合流切成虚拟滚动的"行"：
 * 第 0 行 = 首页顶部区块；之后按展示日期的本地天插日期标题行；
 * 网格行里普通媒体占 1 格，帖子卡片占 2 格（手机 2 列时正好占满一行），放不下就换行。
 * includeHeaders = false 时不插日期标题、也不按天断行，所有照片连续排满（紧凑相册模式）。
 */
export function buildRows(
  items: FeedItem[],
  columns: number,
  includeHome = true,
  includeHeaders = true,
): Row[] {
  const rows: Row[] = includeHome ? [{ type: 'home', key: 'home' }] : []
  let currentDay = ''
  let cells: GridCell[] = []
  let used = 0
  const flush = () => {
    if (cells.length > 0) {
      rows.push({
        type: 'grid',
        key: `g-${rows.length}-${cells[0].item.type}-${cells[0].item.id}`,
        cells,
      })
      cells = []
      used = 0
    }
  }
  for (const item of items) {
    const ts = itemTs(item)
    const day = dayKey(ts)
    if (includeHeaders && day !== currentDay) {
      flush()
      currentDay = day
      rows.push({ type: 'header', key: `h-${day}-${item.type}-${item.id}`, label: dayLabel(ts) })
    }
    const span = item.type === 'post' ? Math.min(2, columns) : 1
    if (used + span > columns) flush()
    cells.push({ item, span })
    used += span
    if (used === columns) flush()
  }
  flush()
  return rows
}
