import { useCallback } from 'react'
import { mediaApi } from '../api/media'
import type { MediaItem, MediaListResponse } from '../api/types'
import { type Direction, useCursorPager } from './useCursorPager'

export type { Direction }

const PAGE_SIZE = 60

export interface MediaPageParams {
  cursor?: string | null
  limit?: number
  direction: Direction
}

/** 分页加载函数：默认是时间轴 /api/media，合集页传入 collectionApi.media 的包装 */
export type MediaPageLoader = (
  params: MediaPageParams,
  signal?: AbortSignal,
) => Promise<MediaListResponse>

/**
 * 游标分页（时间轴 / 合集时间轴通用）。
 * - next_cursor 为 null 表示到底了
 * - 切换倒序/正序会清空列表重新拉第一页
 * - requestSeq / abort / reload 等公共逻辑见 useCursorPager
 * - loadPage 需要是稳定引用（useCallback / 模块级函数），否则会重复拉取
 */
export function useInfiniteMedia(
  initialDirection: Direction = 'desc',
  loadPage: MediaPageLoader = mediaApi.list,
) {
  const load = useCallback(
    (cursor: string | null, direction: Direction, signal: AbortSignal) =>
      loadPage({ cursor, limit: PAGE_SIZE, direction }, signal),
    [loadPage],
  )
  return useCursorPager<MediaItem>(initialDirection, load)
}
