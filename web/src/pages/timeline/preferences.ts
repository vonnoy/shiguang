// 时间轴「视图偏好」：手机列数 / 网格密度 / 显示样式 / 紧凑相册挡位。
//
// 这些选择都持久化在 localStorage（键名统一 `shiguang.*`），刷新页面后保持上次的样子。
// 本文件把「键名 + 选项表 + 读写函数」集中在一起：
//   - 组件只关心「当前值 + 改值函数」，不再到处写 try/catch（隐私模式下 storage 会抛异常）；
//   - 选项表的文案 / 示意图格子数改这里即可，不用碰 Timeline.tsx 的 JSX。
//
// 类型（GridDensity 等）来自 layout.ts：那里放纯布局计算（有单测），这里放「用户偏好」。
import { COMPACT_LEVELS, type CompactLevel, type GridDensity, type GridStyle } from './layout'

const MOBILE_COLS_KEY = 'shiguang.mobileCols'
const DENSITY_KEY = 'shiguang.gridDensity'
const GRID_STYLE_KEY = 'shiguang.gridStyle'
const COMPACT_LEVEL_KEY = 'shiguang.compactLevel'

/** 手机端普通网格的列数（2 = 大图，3 = 紧凑） */
export type MobileCols = 2 | 3

export interface DensityOption {
  id: GridDensity
  label: string
  hint: string
  /** 示意图里画几个小格子 */
  cells: number
}

/** 普通「卡片画廊」的 4 档密度 */
export const DENSITY_OPTIONS: DensityOption[] = [
  { id: 'dense', label: '超紧凑', hint: '一屏看更多照片', cells: 8 },
  { id: 'compact', label: '紧凑', hint: '小尺寸缩略图', cells: 6 },
  { id: 'comfortable', label: '舒适', hint: '默认均衡尺寸', cells: 4 },
  { id: 'spacious', label: '宽松', hint: '大图沉浸浏览', cells: 4 },
]

/** 显示样式：卡片画廊（留白圆角） / 紧凑相册（照片紧挨排列） */
export const GRID_STYLE_OPTIONS: { id: GridStyle; label: string; hint: string }[] = [
  { id: 'card', label: '卡片画廊', hint: '留白圆角，慢慢欣赏' },
  { id: 'compact', label: '紧凑相册', hint: '照片紧挨排列，翻找更快' },
]

/** 紧凑相册的 4 个缩略图挡位 */
export const COMPACT_OPTIONS: { id: CompactLevel; label: string; hint: string }[] = [
  { id: 'large', label: '大图', hint: '缩略图大，一眼看清' },
  { id: 'medium', label: '标准', hint: '日常浏览' },
  { id: 'small', label: '小图', hint: '一屏看更多' },
  { id: 'tiny', label: '超小', hint: '照片多时快速定位' },
]

/** 弹层里的示意图格子列数（与真实屏宽列数无关，仅用于示意疏密） */
export const COMPACT_PREVIEW_COLS: Record<CompactLevel, number> = {
  large: 3,
  medium: 4,
  small: 5,
  tiny: 6,
}

/** 读 localStorage；隐私模式 / 被禁用时 storage 会抛异常，统一当作「没存过」。 */
function readItem(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

/** 写 localStorage；失败时静默忽略——偏好只是锦上添花，不能影响主流程。 */
function writeItem(key: string, value: string): void {
  try {
    localStorage.setItem(key, value)
  } catch {
    // ignore
  }
}

export function readMobileCols(): MobileCols {
  return readItem(MOBILE_COLS_KEY) === '2' ? 2 : 3
}

export function readDensity(): GridDensity {
  const v = readItem(DENSITY_KEY)
  if (v === 'dense' || v === 'compact' || v === 'comfortable' || v === 'spacious') return v
  return 'comfortable'
}

export function readGridStyle(): GridStyle {
  return readItem(GRID_STYLE_KEY) === 'compact' ? 'compact' : 'card'
}

export function readCompactLevel(): CompactLevel {
  const v = readItem(COMPACT_LEVEL_KEY)
  if (v && (COMPACT_LEVELS as string[]).includes(v)) return v as CompactLevel
  return 'large'
}

export function saveMobileCols(v: MobileCols): void {
  writeItem(MOBILE_COLS_KEY, String(v))
}

export function saveDensity(v: GridDensity): void {
  writeItem(DENSITY_KEY, v)
}

export function saveGridStyle(v: GridStyle): void {
  writeItem(GRID_STYLE_KEY, v)
}

export function saveCompactLevel(v: CompactLevel): void {
  writeItem(COMPACT_LEVEL_KEY, v)
}
