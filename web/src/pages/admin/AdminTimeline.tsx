import { useCallback, useEffect, useMemo, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import { mediaApi } from '../../api/media'
import type { AdminPostSummary, MediaItem } from '../../api/types'
import { formatDuration } from '../../components/MediaCard'
import { dayKey, dayLabel } from '../../format'

interface Props {
  password: string
  /** 追加模式：把选中的图追加到这篇帖子的末尾（从帖子编辑器过来） */
  targetPost: { id: number; title: string } | null
  onCancelTarget: () => void
  /** 新建草稿成功后跳到帖子编辑器打开它 */
  onOpenPost: (id: number) => void
}

/**
 * 后台「时间轴」tab：按天铺开全部媒体，整理者刷时间轴圈图（点选顺序 = 帖子里的顺序），
 * 底部操作条可以「新建草稿帖」或「加入已有草稿」，也可以从帖子编辑器过来追加到指定帖子。
 */
export function AdminTimeline({ password, targetPost, onCancelTarget, onOpenPost }: Props) {
  const [media, setMedia] = useState<MediaItem[] | null>(null)
  const [posts, setPosts] = useState<AdminPostSummary[]>([])
  const [selected, setSelected] = useState<number[]>([])
  const [draftPick, setDraftPick] = useState<number | ''>('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      // 翻完媒体列表（每页 200，最多 5 页 = 1000 张）
      const all: MediaItem[] = []
      let cursor: string | null = null
      for (let page = 0; page < 5; page++) {
        const res = await mediaApi.list({ limit: 200, direction: 'desc', cursor })
        all.push(...res.items)
        cursor = res.next_cursor
        if (!cursor) break
      }
      const [list] = await Promise.all([adminApi.posts.list(password)])
      setMedia(all)
      setPosts(list)
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [password])

  useEffect(() => {
    void load()
  }, [load])

  const drafts = useMemo(() => posts.filter((p) => p.status === 'draft'), [posts])

  // 已经在任意帖子里的媒体 id（显示小标记，避免重复圈图）
  const usedInPosts = useMemo(() => {
    const s = new Set<number>()
    for (const p of posts) for (const id of p.media_ids) s.add(id)
    return s
  }, [posts])

  // 按本地拍摄日分组，新的日期在前
  const days = useMemo(() => {
    const groups: { key: string; label: string; items: MediaItem[] }[] = []
    for (const m of media ?? []) {
      const k = dayKey(m.taken_at)
      let g = groups[groups.length - 1]
      if (!g || g.key !== k) {
        g = { key: k, label: dayLabel(m.taken_at), items: [] }
        groups.push(g)
      }
      g.items.push(m)
    }
    return groups
  }, [media])

  const toggle = (id: number) => {
    setMessage(null)
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))
  }

  const createDraft = async () => {
    if (selected.length === 0 || busy) return
    setBusy(true)
    setMessage(null)
    try {
      const detail = await adminApi.posts.create({ media_ids: selected }, password)
      onOpenPost(detail.id)
    } catch (e) {
      setMessage(`新建草稿失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const joinDraft = async () => {
    if (selected.length === 0 || draftPick === '' || busy) return
    setBusy(true)
    setMessage(null)
    try {
      const detail = await adminApi.posts.addMedia(Number(draftPick), selected, password)
      setMessage(`已加入《${detail.title || '未命名草稿'}》，现在共 ${detail.media.length} 张`)
      setSelected([])
      await load()
    } catch (e) {
      setMessage(`加入草稿失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const appendToTarget = async () => {
    if (!targetPost || selected.length === 0 || busy) return
    setBusy(true)
    setMessage(null)
    try {
      const detail = await adminApi.posts.addMedia(targetPost.id, selected, password)
      // 追加完回到帖子编辑器（带上最新的 id 让编辑器重新加载）
      onOpenPost(detail.id)
    } catch (e) {
      setMessage(`追加失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="admin-panel admin-panel--wide">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}
      {targetPost && (
        <div className="admin-banner glass">
          <span>
            正在给《{targetPost.title || '未命名草稿'}
            》追加媒体：点选下面的图片（按点选顺序排到末尾）
          </span>
          <button type="button" className="link-btn" onClick={onCancelTarget}>
            取消
          </button>
        </div>
      )}

      {media === null ? (
        <div className="state">加载中…</div>
      ) : media.length === 0 ? (
        <div className="state">媒体目录里还没有照片或视频</div>
      ) : (
        days.map((day) => (
          <section key={day.key} className="queue-day">
            <div className="queue-day__head">
              <h3>{day.label}</h3>
              <span>{day.items.length} 张</span>
            </div>
            <div className="queue-grid">
              {day.items.map((item) => {
                const idx = selected.indexOf(item.id)
                const isSelected = idx >= 0
                return (
                  <div key={item.id} className={`queue-item ${isSelected ? 'is-selected' : ''}`}>
                    <button
                      type="button"
                      className="queue-item__thumb"
                      onClick={() => toggle(item.id)}
                      aria-pressed={isSelected}
                    >
                      {item.thumb_url ? (
                        <img src={apiUrl(item.thumb_url)} alt="" loading="lazy" />
                      ) : (
                        <div className="media-card__placeholder">无缩略图</div>
                      )}
                      <span className="queue-item__check">{isSelected ? idx + 1 : ''}</span>
                      {usedInPosts.has(item.id) && (
                        <span className="queue-item__flag" title="已经出现在某篇帖子里">
                          帖
                        </span>
                      )}
                      {item.kind === 'video' && (
                        <span className="media-card__badge">
                          {formatDuration(item.duration_ms)}
                        </span>
                      )}
                    </button>
                  </div>
                )
              })}
            </div>
          </section>
        ))
      )}

      {selected.length > 0 && (
        <div className="timeline-bar glass">
          <span className="admin-selected">
            已选 <b>{selected.length}</b> 张（按点选顺序）
            <button type="button" className="link-btn" onClick={() => setSelected([])}>
              清空
            </button>
          </span>
          <div className="timeline-bar__actions">
            {targetPost ? (
              <button
                type="button"
                className="btn btn--primary"
                disabled={busy}
                onClick={() => void appendToTarget()}
              >
                追加到《{targetPost.title || '未命名草稿'}》
              </button>
            ) : (
              <>
                <button
                  type="button"
                  className="btn btn--primary"
                  disabled={busy}
                  onClick={() => void createDraft()}
                >
                  新建草稿帖
                </button>
                {drafts.length > 0 && (
                  <>
                    <select
                      className="admin-select"
                      value={draftPick}
                      onChange={(e) => setDraftPick(e.target.value ? Number(e.target.value) : '')}
                    >
                      <option value="">选择已有草稿…</option>
                      {drafts.map((d) => (
                        <option key={d.id} value={d.id}>
                          {d.title || '未命名草稿'}（{d.media_count} 张）
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className="btn"
                      disabled={busy || draftPick === ''}
                      onClick={() => void joinDraft()}
                    >
                      加入草稿
                    </button>
                  </>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
