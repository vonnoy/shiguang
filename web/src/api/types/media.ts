/** 媒体相关类型（与后端 src/models.rs 对应） */

import type { PostRef } from './posts'

export interface MediaItem {
  id: number
  kind: 'photo' | 'video'
  /** 拍摄时间：UTC Unix 秒（JS 里要 * 1000） */
  taken_at: number
  duration_ms: number | null
  width: number | null
  height: number | null
  /** 缩略图地址（/api/... 相对路径），未生成好时为 null */
  thumb_url: string | null
  /** 原文件地址（支持 Range） */
  file_url: string
  /** 浏览器可直接显示的地址（HEIC/HEVC 自动返回缓存代理） */
  view_url: string
  /** ready 可直接显示；pending 需要先 POST /api/media/{id}/prepare 并轮询 */
  view_state: 'ready' | 'pending' | string
}

export interface MediaDetail extends MediaItem {
  /** 相对媒体目录的路径 */
  path: string
  file_size: number
  /** taken_at 来源：exif / video_meta / mtime */
  taken_at_source: 'exif' | 'video_meta' | 'mtime' | string
  /** 这张媒体出现在哪些已发布帖子里 */
  posts: PostRef[]
  /** Live Photo 伴生视频（照片才有） */
  live_video: MediaItem | null
}

export interface MediaListResponse {
  items: MediaItem[]
  /** null 表示没有下一页 */
  next_cursor: string | null
}

/** GET /api/media/{id}/neighbors：详情页左右切换的相邻媒体（prev 更新，next 更旧） */
export interface MediaNeighbors {
  prev: MediaItem | null
  next: MediaItem | null
}

export interface ScanStatus {
  running: boolean
  total: number
  processed: number
  added: number
  updated: number
  skipped: number
  failed: number
  current: string | null
  started_at: number | null
  finished_at: number | null
  last_error: string | null
}
