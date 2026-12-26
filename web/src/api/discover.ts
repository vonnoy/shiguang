import { apiGet, apiPost, queryString } from './client'
import type { ArchiveYear, HealthOverview, ScanStatus, SearchResponse, TvPlaylist } from './types'

/** 回看率相关接口：归档索引、搜索、TV 片单、扫描。 */
export const discoverApi = {
  archive() {
    return apiGet<ArchiveYear[]>('/api/archive')
  },

  search(q: string) {
    return apiGet<SearchResponse>(`/api/search${queryString({ q })}`)
  },

  tvPlaylist(source = 'auto') {
    return apiGet<TvPlaylist>(`/api/tv/playlist${queryString({ source })}`)
  },

  health() {
    return apiGet<
      HealthOverview & {
        scan_running?: boolean
        scan_processed?: number
        scan_total?: number
        proxy_active?: number
      }
    >('/api/health')
  },

  scanStatus() {
    return apiGet<ScanStatus>('/api/scan')
  },

  /** 手动触发扫描；started=false 表示已经有扫描在跑 */
  scanTrigger() {
    return apiPost<ScanStatus & { started: boolean }>('/api/scan')
  },
}
