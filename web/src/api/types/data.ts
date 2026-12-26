/** 回收站 / 缺失文件 / 数据健康概览类型 */

import type { MediaItem } from './media'

export interface TrashItem extends MediaItem {
  path: string
  deleted_at: number
  days_left: number
  has_file: boolean
}

export interface MissingItem extends MediaItem {
  path: string
  missing_at: number
}

export interface HealthOverview {
  total: number
  missing: number
  no_thumb: number
  pending_auto_tag: number
  trash_count: number
  data_dir_bytes: number
  /** 主数据库文件 / WAL 日志大小（字节） */
  db_bytes: number
  wal_bytes: number
  trash_bytes: number
  proxies_bytes: number
  proxy_max_bytes: number
  backups_bytes: number
  backups_count: number
  disk_free_bytes: number
  places_count: number
  trash_days: number
  lan_urls: string[]
  /** 程序版本与构建信息（build.rs 注入） */
  version: string
  git_sha: string
  build_epoch: number
}

export interface DuplicateGroup {
  hash: string
  count: number
  size: number
  items: MediaItem[]
}

export interface BackupFileInfo {
  name: string
  size: number
  created_at: number
}

export interface SimilarGroup {
  hash: string
  count: number
  items: MediaItem[]
}

export interface FamilyComment {
  id: number
  target_type: 'post' | 'media'
  target_id: number
  author: string
  body: string
  created_at: number
}

export interface ReactionCount {
  emoji: string
  count: number
}

export interface InteractionSummary {
  comments: FamilyComment[]
  reactions: ReactionCount[]
  my_reactions: string[]
}

export interface FamilyPick extends MediaItem {
  added_by: string
  created_at: number
}

export interface PickToggleResponse {
  picked: boolean
  count: number
}
