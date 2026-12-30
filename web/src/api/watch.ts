import { apiGet, apiPost, apiUrl } from './client'
import type { WatchCreateResponse, WatchRoomInfo } from './types'

/** 一起看（同步放映）接口。 */
export const watchApi = {
  /** 创建房间（TV 端）：按片单来源生成快照，返回 6 位房间码与控制密钥 */
  create(source = 'auto') {
    return apiPost<WatchCreateResponse>('/api/watch/rooms', { source })
  },

  /** 房间公开信息（不含控制密钥） */
  info(code: string) {
    return apiGet<WatchRoomInfo>(`/api/watch/rooms/${encodeURIComponent(code)}`)
  },

  /** WebSocket 地址：http(s) → ws(s)，路径走 apiUrl（兼容 VITE_API_BASE 跨域部署） */
  wsUrl(code: string, controlKey?: string) {
    const base = typeof window !== 'undefined' ? window.location.href : 'http://127.0.0.1/'
    const url = new URL(apiUrl(`/api/watch/rooms/${encodeURIComponent(code)}/ws`), base)
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
    if (controlKey) url.searchParams.set('key', controlKey)
    return url.toString()
  },

  /** 遥控邀请链接：控制密钥放在 # 片段里，不会随请求进入服务器日志 / 代理访问日志 */
  inviteUrl(base: string, code: string, controlKey: string) {
    return `${base.replace(/\/+$/, '')}/watch/${encodeURIComponent(code)}#k=${encodeURIComponent(controlKey)}`
  },

  /** 跟看链接：不带控制密钥，只能观看不能控制 */
  followUrl(base: string, code: string) {
    return `${base.replace(/\/+$/, '')}/watch/${encodeURIComponent(code)}`
  },
}
