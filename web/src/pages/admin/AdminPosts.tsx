import { useCallback, useEffect, useMemo, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import type { AdminPostDetail, AdminPostSummary, MediaItem } from '../../api/types'
import { formatDateTime, formatTakenRange } from '../../format'

interface Props {
  password: string
  /** 从时间轴新建/追加后直接打开这篇帖子 */
  focusId: number | null
  /** 编辑器里点"去时间轴追加" */
  onPickMedia: (post: { id: number; title: string }) => void
}

const MAX_TITLE = 100
const MAX_BODY = 10000

/**
 * 后台「帖子」tab：左边草稿/已发布列表，右边极简编辑器：
 * 标题 + 纯文本正文 + 媒体顺序/封面/移除 + 保存 / 发布 / 标精选 / 撤回草稿 / 删除。
 */
export function AdminPosts({ password, focusId, onPickMedia }: Props) {
  const [list, setList] = useState<AdminPostSummary[] | null>(null)
  const [editId, setEditId] = useState<number | null>(null)
  const [detail, setDetail] = useState<AdminPostDetail | null>(null)
  const [title, setTitle] = useState('')
  const [body, setBody] = useState('')
  const [mediaIds, setMediaIds] = useState<number[]>([])
  const [coverId, setCoverId] = useState<number | null>(null)
  const [featured, setFeatured] = useState(false)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  const loadList = useCallback(async () => {
    try {
      const rows = await adminApi.posts.list(password)
      setList(rows)
    } catch (e) {
      setMessage(`加载帖子列表失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }, [password])

  const open = useCallback(
    async (id: number) => {
      setEditId(id)
      setDetail(null)
      setMessage(null)
      try {
        const d = await adminApi.posts.get(id, password)
        setDetail(d)
        setTitle(d.title)
        setBody(d.body)
        setMediaIds(d.media.map((m) => m.id))
        setCoverId(d.cover_media_id)
        setFeatured(d.featured)
      } catch (e) {
        setMessage(`打开帖子失败：${e instanceof Error ? e.message : String(e)}`)
      }
    },
    [password],
  )

  useEffect(() => {
    void loadList()
  }, [loadList])

  useEffect(() => {
    if (focusId != null) void open(focusId)
  }, [focusId, open])

  // 媒体 id → 媒体信息（编辑器缩略图用）：来自最后一次打开/保存的详情
  const mediaLookup = useMemo(() => {
    const map = new Map<number, MediaItem>()
    for (const m of detail?.media ?? []) map.set(m.id, m)
    return map
  }, [detail])

  const newDraft = async () => {
    setBusy(true)
    setMessage(null)
    try {
      const d = await adminApi.posts.create({ media_ids: [] }, password)
      await loadList()
      await open(d.id)
    } catch (e) {
      setMessage(`新建草稿失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  /** 保存当前编辑内容，成功返回最新详情；失败抛错（由调用方决定提示文案） */
  const save = async (): Promise<AdminPostDetail | null> => {
    if (editId == null) return null
    const saved = await adminApi.posts.update(
      editId,
      { title, body, media_ids: mediaIds, cover_media_id: coverId, featured },
      password,
    )
    setDetail(saved)
    setTitle(saved.title)
    setBody(saved.body)
    setMediaIds(saved.media.map((m) => m.id))
    setCoverId(saved.cover_media_id)
    setFeatured(saved.featured)
    await loadList()
    return saved
  }

  const run = async (label: string, fn: () => Promise<void>) => {
    if (busy) return
    setBusy(true)
    setMessage(null)
    try {
      await fn()
    } catch (e) {
      setMessage(`${label}失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const onSave = () =>
    run('保存', async () => {
      await save()
      setMessage('已保存')
    })

  const onPublish = () =>
    run('发布', async () => {
      await save() // 先保存当前编辑，再发布
      if (editId == null) return
      const d = await adminApi.posts.publish(editId, password)
      setDetail(d)
      setFeatured(d.featured)
      await loadList()
      setMessage(d.featured ? '已发布并标为精选，去前台首页看看' : '已发布，去前台首页看看')
    })

  const onUnpublish = () =>
    run('撤回', async () => {
      await save()
      if (editId == null) return
      const d = await adminApi.posts.unpublish(editId, password)
      setDetail(d)
      await loadList()
      setMessage('已撤回草稿箱，前台不再显示')
    })

  const onToggleFeatured = () =>
    run('设置精选', async () => {
      if (editId == null) return
      const saved = await adminApi.posts.update(
        editId,
        { title, body, media_ids: mediaIds, cover_media_id: coverId, featured: !featured },
        password,
      )
      setDetail(saved)
      setFeatured(saved.featured)
      await loadList()
      setMessage(saved.featured ? '已标为精选（每 3 天会在混合流里回到靠前位置）' : '已取消精选')
    })

  const onDelete = () =>
    run('删除', async () => {
      if (!window.confirm('删除这篇帖子？帖子里的照片和视频不会被删除。')) return
      if (editId == null) return
      await adminApi.posts.remove(editId, password)
      setEditId(null)
      setDetail(null)
      await loadList()
      setMessage('已删除帖子')
    })

  const moveMedia = (index: number, delta: number) => {
    const j = index + delta
    if (j < 0 || j >= mediaIds.length) return
    const next = [...mediaIds]
    ;[next[index], next[j]] = [next[j], next[index]]
    setMediaIds(next)
  }

  const removeMedia = (id: number) => {
    setMediaIds((prev) => prev.filter((x) => x !== id))
    if (coverId === id) setCoverId(null) // 封面被移除 → 交回给后端默认用第一张
  }

  const range = formatTakenRange(detail?.taken_from, detail?.taken_to)

  return (
    <div className="admin-panel admin-panel--wide">
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}
      <div className="admin-cols admin-cols--posts">
        <aside className="admin-card glass admin-card--list">
          <div className="admin-card__head">
            <span className="admin-card__title">帖子列表</span>
            <button
              type="button"
              className="btn btn--primary btn--small"
              disabled={busy}
              onClick={() => void newDraft()}
            >
              + 新建草稿
            </button>
          </div>
          {list === null ? (
            <div className="state state--small">加载中…</div>
          ) : list.length === 0 ? (
            <div className="admin-hint">
              还没有帖子。去「时间轴」刷一刷、圈几张图，点「新建草稿帖」就能开始写。
            </div>
          ) : (
            <div className="adm-list">
              <div className="adm-list__caption">全部帖子</div>
              {list.map((p) => (
                <div key={p.id} className={`post-row ${editId === p.id ? 'is-active' : ''}`}>
                  <button type="button" className="post-row__pick" onClick={() => void open(p.id)}>
                    <span className="post-row__cover">
                      {p.cover?.thumb_url ? <img src={apiUrl(p.cover.thumb_url)} alt="" /> : null}
                    </span>
                    <span className="post-row__text">
                      <span className="post-row__title">{p.title || '未命名草稿'}</span>
                      <span className="post-row__meta">
                        <span className={`status-badge status-badge--${p.status}`}>
                          {p.status === 'published' ? '已发布' : '草稿'}
                        </span>
                        {p.featured && (
                          <span className="status-badge status-badge--featured">精选</span>
                        )}
                        <span>{p.media_count} 张</span>
                      </span>
                    </span>
                  </button>
                </div>
              ))}
            </div>
          )}
        </aside>

        <div className="admin-editor glass adm-editor">
          {editId == null ? (
            <div className="state">选一篇帖子编辑，或者新建草稿</div>
          ) : !detail ? (
            <div className="state">加载中…</div>
          ) : (
            <>
              <div className="admin-editor__status">
                <span className={`status-badge status-badge--${detail.status}`}>
                  {detail.status === 'published' ? '已发布' : '草稿'}
                </span>
                {detail.featured && (
                  <span className="status-badge status-badge--featured">精选</span>
                )}
                {detail.published_at != null && (
                  <span className="admin-hint">{formatDateTime(detail.published_at)} 发布</span>
                )}
                {range && <span className="admin-hint">{range}</span>}
              </div>

              <div className="adm-section-title">基础信息</div>
              <label className="admin-label" htmlFor="post-title">
                标题（{title.trim().length}/{MAX_TITLE}）
              </label>
              <input
                id="post-title"
                className="admin-input"
                value={title}
                maxLength={MAX_TITLE}
                onChange={(e) => setTitle(e.target.value)}
                placeholder="给这篇帖子起个标题"
              />

              <label className="admin-label" htmlFor="post-body">
                正文（纯文本，{body.length}/{MAX_BODY} 字）
              </label>
              <textarea
                id="post-body"
                className="admin-textarea admin-textarea--post"
                rows={8}
                maxLength={MAX_BODY}
                value={body}
                onChange={(e) => setBody(e.target.value)}
                placeholder="写点当时的故事…"
              />

              <div className="adm-section-title">帖子媒体</div>
              <div className="admin-label">
                帖子里的媒体（{mediaIds.length} 张，按顺序播放；点"封面"选卡片封面）
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => onPickMedia({ id: detail.id, title })}
                >
                  ＋ 去时间轴选图追加
                </button>
              </div>
              {mediaIds.length === 0 ? (
                <div className="admin-hint">
                  还没有媒体。点上面"去时间轴选图追加"，或者回时间轴圈图新建草稿。
                </div>
              ) : (
                <div className="post-media-edit">
                  {mediaIds.map((id, index) => {
                    const m = mediaLookup.get(id)
                    const isCover = coverId === id || (coverId == null && index === 0)
                    return (
                      <div
                        key={id}
                        className={`post-media-edit__item ${isCover ? 'is-cover' : ''}`}
                      >
                        <span className="post-media-edit__no">{index + 1}</span>
                        <span className="post-media-edit__thumb">
                          {m?.thumb_url ? <img src={apiUrl(m.thumb_url)} alt="" /> : null}
                        </span>
                        <span className="post-media-edit__ops">
                          <button
                            type="button"
                            disabled={index === 0}
                            onClick={() => moveMedia(index, -1)}
                            title="前移"
                          >
                            ↑
                          </button>
                          <button
                            type="button"
                            disabled={index === mediaIds.length - 1}
                            onClick={() => moveMedia(index, 1)}
                            title="后移"
                          >
                            ↓
                          </button>
                        </span>
                        <button
                          type="button"
                          className={`post-media-edit__cover ${isCover ? 'is-active' : ''}`}
                          onClick={() => setCoverId(id)}
                        >
                          {isCover ? '封面' : '设为封面'}
                        </button>
                        <button
                          type="button"
                          className="post-media-edit__del"
                          onClick={() => removeMedia(id)}
                        >
                          移除
                        </button>
                      </div>
                    )
                  })}
                </div>
              )}

              <div className="post-actions">
                <button type="button" className="btn" disabled={busy} onClick={() => void onSave()}>
                  保存
                </button>
                {detail.status === 'draft' ? (
                  <button
                    type="button"
                    className="btn btn--primary"
                    disabled={busy}
                    onClick={() => void onPublish()}
                  >
                    发布
                  </button>
                ) : (
                  <>
                    <button
                      type="button"
                      className="btn btn--primary"
                      disabled={busy}
                      onClick={() => void onSave()}
                    >
                      保存修改
                    </button>
                    <button
                      type="button"
                      className="btn"
                      disabled={busy}
                      onClick={() => void onUnpublish()}
                    >
                      撤回草稿
                    </button>
                  </>
                )}
                <button
                  type="button"
                  className={`btn ${featured ? 'btn--featured' : ''}`}
                  disabled={busy}
                  onClick={() => void onToggleFeatured()}
                >
                  {featured ? '★ 已标精选（点击取消）' : '☆ 标为精选'}
                </button>
                <div className="topbar__spacer" />
                <button
                  type="button"
                  className="btn btn--danger"
                  disabled={busy}
                  onClick={() => void onDelete()}
                >
                  删除帖子
                </button>
              </div>
              <p className="admin-hint">
                草稿只有后台能看到；发布后出现在前台首页混合流里。精选帖在混合流里每 3
                天刷新一次排序时间，不会随时间沉底。
              </p>
            </>
          )}
        </div>
      </div>
    </div>
  )
}
