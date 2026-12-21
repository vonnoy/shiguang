/** 家庭动态（GET /api/family/activity） */
export interface FamilyActivityItem {
  kind: 'comment' | 'reaction' | 'pick' | string
  target_type: 'post' | 'media' | string
  target_id: number
  actor: string
  body: string | null
  emoji: string | null
  created_at: number
  media_id: number | null
  media_kind: string | null
  thumb_url: string | null
  view_url: string | null
  view_state: string | null
  target_title: string | null
}

export interface FamilyActivity {
  items: FamilyActivityItem[]
}
