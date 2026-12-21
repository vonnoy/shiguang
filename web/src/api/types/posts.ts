/** 帖子 / 混合流相关类型 */

import type { MediaItem } from './media'

export interface PostRef {
  id: number
  title: string
}

/** 混合流里的媒体卡片：媒体本身 + 它出现在哪些已发布帖子里 */
export interface FeedMedia extends MediaItem {
  posts: PostRef[]
}

/** 帖子卡片（混合流 / 那年今日） */
export interface PostCard {
  id: number
  title: string
  excerpt: string
  cover: MediaItem | null
  media_count: number
  taken_from: number | null
  taken_to: number | null
  published_at: number
  featured: boolean
  /** 归并排序用的有效时间：普通帖 = published_at；精选帖每 3 天刷新一次 */
  sort_ts: number
}

/** 混合流的一行：Media 带 type:'media'，Post 带 type:'post' */
export type FeedItem = ({ type: 'media' } & FeedMedia) | ({ type: 'post' } & PostCard)

export interface FeedResponse {
  items: FeedItem[]
  next_cursor: string | null
}

/** 帖子详情（浏览者） */
export interface PostDetail {
  id: number
  title: string
  body: string
  published_at: number
  featured: boolean
  cover_media_id: number | null
  taken_from: number | null
  taken_to: number | null
  media: MediaItem[]
}

/** 后台帖子列表项 */
export interface AdminPostSummary {
  id: number
  title: string
  status: 'draft' | 'published'
  featured: boolean
  published_at: number | null
  updated_at: number
  cover: MediaItem | null
  media_count: number
  media_ids: number[]
  taken_from: number | null
  taken_to: number | null
}

/** 后台帖子编辑视图 */
export interface AdminPostDetail {
  id: number
  title: string
  body: string
  status: 'draft' | 'published'
  featured: boolean
  published_at: number | null
  cover_media_id: number | null
  taken_from: number | null
  taken_to: number | null
  media: MediaItem[]
  created_at: number
  updated_at: number
}
