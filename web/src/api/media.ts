import { apiGet, apiPost, apiRequest, apiUrl, queryString } from './client'
import type { HideReason, MediaDetail, MediaListResponse, MediaNeighbors } from './types'

/** 响应式缩略图档位（与后端 `/api/media/{id}/thumb?w=` 的白名单一致） */
export const THUMB_WIDTHS = [320, 640, 1280] as const
export type ThumbWidth = (typeof THUMB_WIDTHS)[number]

/** 给缩略图地址拼上档位参数：`/api/media/1/thumb` → `/api/media/1/thumb?w=640` */
export function thumbTierUrl(
  thumbUrl: string | null | undefined,
  width: ThumbWidth,
): string | null {
  if (!thumbUrl) return null
  const base = apiUrl(thumbUrl)
  return `${base}${base.includes('?') ? '&' : '?'}w=${width}`
}

/** 生成 `srcSet`（320w / 640w / 1280w），由浏览器根据屏幕 DPR 和 `sizes` 自动选择档位 */
export function thumbTierSrcSet(thumbUrl: string | null | undefined): string | undefined {
  if (!thumbUrl) return undefined
  return THUMB_WIDTHS.map((w) => `${thumbTierUrl(thumbUrl, w)} ${w}w`).join(', ')
}

export interface MediaListParams {
  cursor?: string | null
  limit?: number
  direction?: 'desc' | 'asc'
}

/** 媒体接口：时间轴分页、详情、相邻切换、显示代理准备、按设备隐藏。 */
export const mediaApi = {
  list(params: MediaListParams = {}, signal?: AbortSignal) {
    return apiGet<MediaListResponse>(`/api/media${queryString({ ...params })}`, undefined, signal)
  },

  detail(id: number) {
    return apiGet<MediaDetail>(`/api/media/${id}`)
  },

  neighbors(id: number) {
    return apiGet<MediaNeighbors>(`/api/media/${id}/neighbors`)
  },

  /** 幂等触发 HEIC/HEVC 显示代理生成，返回当前 view_state（ready / pending / failed）；force 忽略失败冷却重试 */
  prepare(id: number, force = false) {
    return apiPost<{ view_state: string; progress?: number | null; error?: string }>(
      `/api/media/${id}/prepare${force ? '?force=1' : ''}`,
    )
  },

  /** 撤销本设备对某张媒体的隐藏 */
  unhide(mediaId: number) {
    return apiPost<null>('/api/hide/restore', { media_id: mediaId })
  },

  /** 在某台设备上隐藏一张媒体（不删原文件） */
  hide(mediaId: number, reason: HideReason) {
    return apiRequest<null>('/api/hide', {
      method: 'POST',
      body: { media_id: mediaId, reason },
    })
  },
}
