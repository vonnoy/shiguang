/** 合集 / 标签 / 自动合集 / 自动打标相关类型 */

import type { MediaItem } from './media'

/** 标签维度：地点 / 主题 / 人物 / 事件（只给整理者看，浏览者界面不出现这个词） */
export type Dimension = 'location' | 'subject' | 'person' | 'event'

export interface TagBrief {
  id: number
  dimension: Dimension
  value: string
}

export interface TagWithCount extends TagBrief {
  count: number
  /** 系统自动创建/管理的标签（后台显示"自动"标记） */
  auto: boolean
}

/** 首页合集入口卡片 */
export interface CollectionSummary {
  dimension: Dimension
  /** 对浏览者只展示 value（如"客厅""小猫"） */
  value: string
  description: string
  count: number
  cover: MediaItem | null
}

/** 浏览者合集页顶部信息 */
export interface CollectionDetail {
  dimension: Dimension
  value: string
  description: string
  total: number
  cover: MediaItem | null
  pinned: MediaItem[]
}

/** 整理者后台的合集编辑数据 */
export interface AdminCollectionDetail {
  dimension: Dimension
  value: string
  description: string
  total: number
  pinned_ids: number[]
  pinned: MediaItem[]
}

/** 待整理队列里的媒体：媒体字段 + 当前标签 */
export interface AdminQueueItem extends MediaItem {
  reviewed: boolean
  tags: TagBrief[]
}

export interface QueueDay {
  date: string
  year: number
  md: string
  items: AdminQueueItem[]
}

export interface BatchTagResponse {
  media_count: number
  added: number
  removed: number
  tags: TagBrief[]
}

/** 浏览者看到的自动合集卡片 */
export interface AutoCollectionSummary {
  id: number
  /** location_month（同月同地点）| event（事件簇） */
  kind: string
  label: string
  description: string
  count: number
  cover: MediaItem | null
  pinned: boolean
}

/** 自动合集详情（全部媒体，新的在前） */
export interface AutoCollectionDetail extends AutoCollectionSummary {
  items: MediaItem[]
}

/** 后台自动合集管理项 */
export interface AdminAutoCollection extends AutoCollectionSummary {
  ignored: boolean
}

/** 地点映射表（data/places.json）里的一条 */
export interface PlaceView {
  name: string
  lat: number
  lon: number
  /** 匹配半径（米） */
  radius_m: number
}

/** GET /api/admin/auto-tag：自动打标任务状态 + 当前地点映射表 */
export interface AutoTagOverview {
  running: boolean
  /** 本次触发方式 manual / scan */
  trigger: 'manual' | 'scan' | string | null
  total: number
  processed: number
  /** 本次新增了地点标签关联的媒体数 */
  tagged: number
  /** 本次识别并同步的事件簇数量（同天同地点 ≥3 张） */
  events: number
  /** 已完成、本次跳过的媒体数 */
  skipped: number
  failed: number
  current: string | null
  started_at: number | null
  finished_at: number | null
  last_error: string | null
  /** 地点映射表路径（data 目录下 places.json） */
  places_file: string
  places: PlaceView[]
  /** 地点映射表解析失败原因（文件不存在不算错） */
  places_error: string | null
}

/** POST /api/admin/tags/merge：把 from 合并进 into 的结果 */
export interface MergeTagsResponse {
  /** 迁入目标标签的新关联数 */
  moved: number
  /** 目标标签原本就有而被去重的关联数 */
  deduped: number
  into: TagBrief
}

/** GET /api/admin/places/candidates：从照片 GPS 聚类出来的候选地点 */
export interface PlaceCandidate {
  key: string
  lat: number
  lon: number
  radius_m: number
  count: number
  first_taken_at: number
  last_taken_at: number
  sample_media_ids: number[]
  existing_place: string | null
}

export interface SavePlacesResponse {
  places: PlaceView[]
  auto_tag_started: boolean
}

export interface ClearAutoTagsResponse {
  removed_links: number
  removed_media_records: number
  removed_tags: number
}
