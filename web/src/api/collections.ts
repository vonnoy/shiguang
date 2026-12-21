import { apiGet, queryString } from './client'
import type { MediaListParams } from './media'
import type {
  AutoCollectionDetail,
  AutoCollectionSummary,
  CollectionDetail,
  CollectionSummary,
  MediaListResponse,
} from './types'

function segment(value: string): string {
  return encodeURIComponent(value)
}

/** 浏览者侧合集 / 自动合集接口（只读）。 */
export const collectionApi = {
  list() {
    return apiGet<CollectionSummary[]>('/api/collections')
  },

  detail(dimension: string, value: string) {
    return apiGet<CollectionDetail>(`/api/collections/${segment(dimension)}/${segment(value)}`)
  },

  media(
    dimension: string,
    value: string,
    params: MediaListParams = {},
    signal?: AbortSignal,
  ) {
    return apiGet<MediaListResponse>(
      `/api/collections/${segment(dimension)}/${segment(value)}/media${queryString({ ...params })}`,
      undefined,
      signal,
    )
  },

  autoList() {
    return apiGet<AutoCollectionSummary[]>('/api/auto-collections')
  },

  autoDetail(id: number) {
    return apiGet<AutoCollectionDetail>(`/api/auto-collections/${id}`)
  },
}
