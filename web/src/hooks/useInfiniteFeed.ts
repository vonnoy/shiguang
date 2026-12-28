import { useCallback } from 'react'
import { type FeedParams, feedApi } from '../api/feed'
import type { FeedItem } from '../api/types'
import { type Direction, useCursorPager } from './useCursorPager'

export type { Direction }

const PAGE_SIZE = 30

/**
 * 首页混合流（媒体 + 帖子）的游标分页。
 * - 传入 anchorMediaId：第一页从这张媒体所在位置开始（帖子详情里"回时间轴看这张"用）
 * - 传入 anchorTs：第一页从该时间点往更旧方向取（时间轴年/月跳转）
 * - 切换倒序/正序会清空重新拉第一页；正序时忽略锚点（从最早开始）
 * - 公共分页逻辑（requestSeq / abort / reload）见 useCursorPager
 */
export function useInfiniteFeed(
  initialDirection: Direction = 'desc',
  anchorMediaId?: number,
  anchorTs?: number,
) {
  const loadPage = useCallback(
    (cursor: string | null, direction: Direction, signal: AbortSignal) => {
      const params: FeedParams = { limit: PAGE_SIZE, direction }
      if (cursor) {
        params.cursor = cursor
      } else if (direction === 'desc') {
        if (anchorMediaId) params.anchorMediaId = anchorMediaId
        else if (anchorTs) params.anchorTs = anchorTs
      }
      return feedApi.list(params, signal)
    },
    [anchorMediaId, anchorTs],
  )
  return useCursorPager<FeedItem>(initialDirection, loadPage)
}
