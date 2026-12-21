import { apiRequest } from './client'

export interface ViewerSession {
  required: boolean
  authenticated: boolean
  open?: boolean
}

/** 浏览端访问口令（public 模式配置 SHIGUANG_VIEWER_PASSWORD 后生效） */
export const viewerApi = {
  session() {
    return apiRequest<ViewerSession>('/api/viewer/session')
  },
  login(password: string) {
    return apiRequest<{ ok: boolean }>('/api/viewer/login', {
      method: 'POST',
      body: { password },
    })
  },
  logout() {
    return apiRequest<{ ok: boolean }>('/api/viewer/logout', { method: 'POST' })
  },
}
