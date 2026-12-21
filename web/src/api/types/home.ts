/** 首页聚合 / 归档 / 搜索 / TV 模式类型 */

import type { AutoCollectionSummary, CollectionSummary } from './collections'
import type { MediaItem } from './media'
import type { PostCard } from './posts'

/** 首页顶部"今天 / 最近"区块 */
export interface TodaySection {
  /** today = 今天拍摄的；recent = 今天还没有，退到最近有内容的一天；empty = 库里没东西 */
  mode: 'today' | 'recent' | 'empty'
  /** 这批媒体所属的本地日期 "YYYY-MM-DD" */
  date: string | null
  items: MediaItem[]
}

/** "那年今日"里某一年的一组：媒体 + 往年今天发布的帖子 */
export interface OnThisDayGroup {
  year: number
  /** 那一年这一天媒体 + 帖子的总条数（items / posts 只是前几条） */
  total: number
  items: MediaItem[]
  posts: PostCard[]
}

export interface IngestSource {
  /** 文件所在子目录（相对媒体目录）；根目录下的文件叫"根目录" */
  name: string
  count: number
}

/** 今天新增 N 张，来自 sources */
export interface IngestBanner {
  count: number
  sources: IngestSource[]
}

/** GET /api/home */
export interface HomeOverview {
  today: TodaySection
  on_this_day: OnThisDayGroup[]
  ingest: IngestBanner
  /** 服务器本地"今天" "YYYY-MM-DD" */
  today_date: string
  /** 首页合集入口 */
  collections: CollectionSummary[]
  /** 自动生成的合集（同月同地点 / 事件簇） */
  auto_collections: AutoCollectionSummary[]
}

export interface ArchiveMonth {
  month: string
  count: number
}

export interface ArchiveYear {
  year: number
  count: number
  months: ArchiveMonth[]
}

export interface SearchResponse {
  collections: CollectionSummary[]
  auto_collections: AutoCollectionSummary[]
  posts: PostCard[]
}

export interface TvItem extends MediaItem {
  caption: string
  source: string
}

export interface TvPlaylist {
  items: TvItem[]
  generated_at: number
}
