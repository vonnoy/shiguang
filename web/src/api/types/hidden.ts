/** 设备维度隐藏相关类型 */

import type { MediaItem } from './media'

export type HideReason = 'duplicate' | 'ugly' | 'private'

export interface HiddenItem {
  viewer_id: string
  hidden_at: number
  media: MediaItem
}

export interface HiddenGroup {
  reason: HideReason
  items: HiddenItem[]
}
