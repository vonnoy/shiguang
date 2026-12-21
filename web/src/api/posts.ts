import { apiGet } from './client'
import type { PostDetail } from './types'

/** 浏览者帖子接口（只读、只返回已发布）。 */
export const postApi = {
  detail(id: number) {
    return apiGet<PostDetail>(`/api/posts/${id}`)
  },
}
