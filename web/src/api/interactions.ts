import { apiGet, apiPost } from './client'
import type {
  FamilyActivity,
  FamilyComment,
  FamilyPick,
  InteractionSummary,
  PickToggleResponse,
} from './types'

/** 家庭互动接口：评论、表情回应、家庭片单。 */
export const interactionApi = {
  summary(targetType: 'post' | 'media', targetId: number) {
    return apiGet<InteractionSummary>(`/api/interactions/${targetType}/${targetId}`)
  },

  addComment(targetType: 'post' | 'media', targetId: number, author: string, body: string) {
    return apiPost<FamilyComment>(`/api/interactions/${targetType}/${targetId}/comments`, {
      author,
      body,
    })
  },

  toggleReaction(targetType: 'post' | 'media', targetId: number, emoji: string) {
    return apiPost<InteractionSummary>(`/api/interactions/${targetType}/${targetId}/reactions`, {
      emoji,
    })
  },

  picks() {
    return apiGet<FamilyPick[]>('/api/family/picks')
  },

  activity() {
    return apiGet<FamilyActivity>('/api/family/activity')
  },

  togglePick(mediaId: number) {
    return apiPost<PickToggleResponse>(`/api/family/picks/${mediaId}`)
  },
}
