import { apiGet, queryString } from './client'
import type { FeedResponse } from './types'

export interface FeedParams {
  cursor?: string | null
  limit?: number
  direction?: 'desc' | 'asc'
  /** 从这张媒体开始往更旧方向取（只能和第一页一起用） */
  anchorMediaId?: number
  /** 从该 Unix 秒往更旧方向取（时间轴年/月跳转） */
  anchorTs?: number
}

/** 首页混合流（媒体 + 帖子）接口。 */
export const feedApi = {
  list(params: FeedParams = {}, signal?: AbortSignal) {
    return apiGet<FeedResponse>(
      `/api/feed${queryString({
        cursor: params.cursor,
        limit: params.limit,
        direction: params.direction,
        anchor_media_id: params.anchorMediaId,
        anchor_ts: params.anchorTs,
      })}`,
      undefined,
      signal,
    )
  },
}
