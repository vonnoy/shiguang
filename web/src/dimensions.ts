import type { Dimension } from './api/types'

/** 标签维度的中文名（只在整理者后台出现，浏览者界面不显示"维度/标签"） */
export const DIMENSIONS: Dimension[] = ['subject', 'location', 'person', 'event']

export const DIMENSION_LABELS: Record<Dimension, string> = {
  subject: '主题',
  location: '地点',
  person: '人物',
  event: '事件',
}
