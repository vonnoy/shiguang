// 整理者后台接口：通过登录后的 HttpOnly Cookie 会话认证（兼容接口保留 _password 参数但不发送）。

import { apiRequest, apiUrl, queryString } from './client'
import type {
  AdminAutoCollection,
  AdminCollectionDetail,
  AdminPostDetail,
  AdminPostSummary,
  AutoTagOverview,
  BackupFileInfo,
  BatchTagResponse,
  ClearAutoTagsResponse,
  Dimension,
  DuplicateGroup,
  HealthOverview,
  HiddenGroup,
  MergeTagsResponse,
  MissingItem,
  PlaceCandidate,
  PlaceView,
  QueueDay,
  SavePlacesResponse,
  SimilarGroup,
  TagBrief,
  TagWithCount,
  TrashItem,
} from './types'

function adminGet<T>(path: string, _password?: string): Promise<T> {
  return apiRequest<T>(path)
}

function adminSend<T>(
  method: 'POST' | 'PUT' | 'PATCH' | 'DELETE',
  path: string,
  _password?: string,
  body?: unknown,
): Promise<T> {
  return apiRequest<T>(path, { method, body })
}

export interface TagInput {
  dimension: Dimension
  value: string
}

export interface BatchTagInput {
  media_ids: number[]
  add?: TagInput[]
  remove?: TagInput[]
  mark_reviewed?: boolean
}

export interface UpdateCollectionInput {
  description: string
  pinned_media_ids: number[]
}

export interface CreatePostInput {
  media_ids?: number[]
  title?: string
  body?: string
}

export interface UpdatePostInput {
  title: string
  body: string
  media_ids: number[]
  cover_media_id: number | null
  featured: boolean
}

const enc = encodeURIComponent

/** 整理者后台接口集合（按业务域分组）。 */
export const adminApi = {
  /** 口令登录（服务端设置 HttpOnly 会话 Cookie） */
  login(password: string) {
    return apiRequest<{ ok: boolean }>('/api/admin/login', {
      method: 'POST',
      body: { password },
    })
  },

  /** 退出登录（清除会话 Cookie） */
  logout() {
    return apiRequest<{ ok: boolean }>('/api/admin/logout', { method: 'POST' })
  },

  /** 校验当前会话是否有效；open=true 表示内网部署免密模式 */
  session(_password?: string) {
    return adminGet<{ ok: boolean; open?: boolean }>('/api/admin/session', _password)
  },

  tags: {
    list(_password?: string) {
      return adminGet<TagWithCount[]>('/api/admin/tags', _password)
    },
    create(tag: TagInput, _password?: string) {
      return adminSend<TagBrief>('POST', '/api/admin/tags', _password, tag)
    },
    remove(id: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/tags/${id}`, _password)
    },
    merge(fromId: number, intoId: number, _password?: string) {
      return adminSend<MergeTagsResponse>('POST', '/api/admin/tags/merge', _password, {
        from_id: fromId,
        into_id: intoId,
      })
    },
  },

  queue: {
    list(days: number, _password?: string) {
      return adminGet<QueueDay[]>(`/api/admin/queue${queryString({ days })}`, _password)
    },
  },

  media: {
    batchTag(req: BatchTagInput, _password?: string) {
      return adminSend<BatchTagResponse>('POST', '/api/admin/media/tags', _password, req)
    },
    /** 移入回收站（软删） */
    remove(id: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/media/${id}`, _password)
    },
    /** 批量移入回收站 */
    trashMany(ids: number[], _password?: string) {
      return adminSend<{ moved: number }>('POST', '/api/admin/media/trash', _password, { ids })
    },
  },

  collections: {
    get(dimension: string, value: string, _password?: string) {
      return adminGet<AdminCollectionDetail>(
        `/api/admin/collections/${enc(dimension)}/${enc(value)}`,
        _password,
      )
    },
    update(
      dimension: string,
      value: string,
      req: UpdateCollectionInput,
      _password?: string,
    ) {
      return adminSend<AdminCollectionDetail>(
        'PUT',
        `/api/admin/collections/${enc(dimension)}/${enc(value)}`,
        _password,
        req,
      )
    },
  },

  posts: {
    list(_password?: string) {
      return adminGet<AdminPostSummary[]>('/api/admin/posts', _password)
    },
    get(id: number, _password?: string) {
      return adminGet<AdminPostDetail>(`/api/admin/posts/${id}`, _password)
    },
    create(req: CreatePostInput, _password?: string) {
      return adminSend<AdminPostDetail>('POST', '/api/admin/posts', _password, req)
    },
    update(id: number, req: UpdatePostInput, _password?: string) {
      return adminSend<AdminPostDetail>('PUT', `/api/admin/posts/${id}`, _password, req)
    },
    addMedia(id: number, mediaIds: number[], _password?: string) {
      return adminSend<AdminPostDetail>('POST', `/api/admin/posts/${id}/media`, _password, {
        media_ids: mediaIds,
      })
    },
    publish(id: number, _password?: string) {
      return adminSend<AdminPostDetail>('POST', `/api/admin/posts/${id}/publish`, _password)
    },
    unpublish(id: number, _password?: string) {
      return adminSend<AdminPostDetail>('POST', `/api/admin/posts/${id}/unpublish`, _password)
    },
    remove(id: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/posts/${id}`, _password)
    },
  },

  hidden: {
    list(_password?: string) {
      return adminGet<HiddenGroup[]>('/api/admin/hidden', _password)
    },
    restore(viewerId: string, mediaId: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/hidden/${enc(viewerId)}/${mediaId}`, _password)
    },
  },

  autoTag: {
    overview(_password?: string) {
      return adminGet<AutoTagOverview>('/api/admin/auto-tag', _password)
    },
    start(_password?: string) {
      return adminSend<{ started: boolean }>('POST', '/api/admin/auto-tag', _password)
    },
    clear(_password?: string) {
      return adminSend<ClearAutoTagsResponse>('POST', '/api/admin/auto-tag/clear', _password)
    },
    candidates(_password?: string) {
      return adminGet<PlaceCandidate[]>('/api/admin/places/candidates', _password)
    },
  },

  places: {
    save(places: PlaceView[], _password?: string) {
      return adminSend<SavePlacesResponse>('PUT', '/api/admin/places', _password, {
        places: places.map((p) => ({
          name: p.name,
          lat: p.lat,
          lon: p.lon,
          radius_m: p.radius_m,
        })),
      })
    },
  },

  autoCollections: {
    list(_password?: string) {
      return adminGet<AdminAutoCollection[]>('/api/admin/auto-collections', _password)
    },
    setPin(id: number, value: boolean, _password?: string) {
      return adminSend<null>('POST', `/api/admin/auto-collections/${id}/pin`, _password, { value })
    },
    setIgnore(id: number, value: boolean, _password?: string) {
      return adminSend<null>('POST', `/api/admin/auto-collections/${id}/ignore`, _password, { value })
    },
  },

  duplicates: {
    list(_password?: string) {
      return adminGet<DuplicateGroup[]>('/api/admin/duplicates', _password)
    },
  },

  similar: {
    list(_password?: string, threshold = 6) {
      return adminGet<SimilarGroup[]>(
        `/api/admin/similar${queryString({ threshold })}`,
        _password,
      )
    },
  },

  backups: {
    list(_password?: string) {
      return adminGet<BackupFileInfo[]>('/api/admin/backups', _password)
    },
    create(_password?: string) {
      return adminSend<BackupFileInfo>('POST', '/api/admin/backups', _password)
    },
    remove(name: string, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/backups/${enc(name)}`, _password)
    },
    restore(name: string, _password?: string) {
      return adminSend<{ staged: boolean; message: string }>(
        'POST',
        `/api/admin/backups/${enc(name)}/restore`,
        _password,
      )
    },
    import(file: File) {
      return apiRequest<{ staged: boolean; message: string }>('/api/admin/backups/import', {
        method: 'POST',
        rawBody: file,
        timeoutMs: 0,
      })
    },
    downloadUrl(name: string) {
      return apiUrl(`/api/admin/backups/${enc(name)}/download`)
    },
  },

  data: {
    health(_password?: string) {
      return adminGet<HealthOverview>('/api/admin/health', _password)
    },
    missing(_password?: string) {
      return adminGet<MissingItem[]>('/api/admin/missing', _password)
    },
    trash(_password?: string) {
      return adminGet<TrashItem[]>('/api/admin/trash', _password)
    },
    restoreTrash(id: number, _password?: string) {
      return adminSend<null>('POST', `/api/admin/trash/${id}/restore`, _password)
    },
    purgeTrash(id: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/trash/${id}`, _password)
    },
    emptyTrash(_password?: string) {
      return adminSend<{ purged: number }>('DELETE', '/api/admin/trash', _password)
    },
    removeMissing(id: number, _password?: string) {
      return adminSend<null>('DELETE', `/api/admin/missing/${id}`, _password)
    },
    /** 上传替换文件重新定位缺失媒体 */
    relocateMissing(id: number, file: File) {
      const fd = new FormData()
      fd.append('file', file, file.name)
      return apiRequest<{ relocated: boolean; path: string }>(`/api/admin/missing/${id}/relocate`, {
        method: 'POST',
        rawBody: fd,
        timeoutMs: 0,
      })
    },
  },
}
