import { apiGet } from './client'
import type { HomeOverview } from './types'

/** 首页聚合接口。 */
export const homeApi = {
  overview() {
    return apiGet<HomeOverview>('/api/home')
  },
}
