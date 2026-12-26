import { useCallback, useEffect, useMemo, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import { collectionApi } from '../../api/collections'
import type { AdminCollectionDetail, Dimension, MediaItem, TagWithCount } from '../../api/types'
import { DIMENSION_LABELS, DIMENSIONS } from '../../dimensions'

const MAX_PINNED = 3

interface Selected {
  dimension: Dimension
  value: string
}

/**
 * 整理者后台 → 合集管理：
 * 左边是自动聚合出来的合集列表（= 标签 + 关联媒体），右边编辑简介和置顶图（最多 3 张）。
 */
export function AdminCollections({ password }: { password: string }) {
  const [tags, setTags] = useState<TagWithCount[] | null>(null)
  const [current, setCurrent] = useState<Selected | null>(null)
  const [detail, setDetail] = useState<AdminCollectionDetail | null>(null)
  const [media, setMedia] = useState<MediaItem[]>([])
  const [description, setDescription] = useState('')
  const [pinnedIds, setPinnedIds] = useState<number[]>([])
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)
  // 标签合并（把近义标签并入主标签）
  const [mergeFrom, setMergeFrom] = useState<TagWithCount | null>(null)
  const [mergeIntoId, setMergeIntoId] = useState<number | null>(null)
  const [mergeBusy, setMergeBusy] = useState(false)

  const loadTags = useCallback(async () => {
    try {
      const t = await adminApi.tags.list(password)
      setTags(t)
      return t
    } catch (e) {
      setMessage(`加载合集列表失败：${e instanceof Error ? e.message : String(e)}`)
      return null
    }
  }, [password])

  useEffect(() => {
    void loadTags()
  }, [loadTags])

  // 合并弹层打开时按 Esc 关闭
  useEffect(() => {
    if (!mergeFrom) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !mergeBusy) {
        setMergeFrom(null)
        setMergeIntoId(null)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [mergeFrom, mergeBusy])

  const open = async (sel: Selected) => {
    setCurrent(sel)
    setDetail(null)
    setMedia([])
    setMessage(null)
    try {
      const [adminDetail, list] = await Promise.all([
        adminApi.collections.get(sel.dimension, sel.value, password),
        collectionApi.media(sel.dimension, sel.value, { limit: 200, direction: 'desc' }),
      ])
      setDetail(adminDetail)
      setDescription(adminDetail.description)
      setPinnedIds(adminDetail.pinned_ids)
      setMedia(list.items)
    } catch (e) {
      setMessage(`加载合集失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  // 置顶预览要用到的媒体信息：置顶列表 + 合集媒体里找
  const lookup = useMemo(() => {
    const map = new Map<number, MediaItem>()
    for (const m of detail?.pinned ?? []) map.set(m.id, m)
    for (const m of media) map.set(m.id, m)
    return map
  }, [detail, media])

  const togglePin = (id: number) => {
    if (pinnedIds.includes(id)) {
      setPinnedIds(pinnedIds.filter((x) => x !== id))
      return
    }
    if (pinnedIds.length >= MAX_PINNED) {
      setMessage(`最多置顶 ${MAX_PINNED} 张`)
      return
    }
    setPinnedIds([...pinnedIds, id])
  }

  const movePin = (index: number, delta: number) => {
    const j = index + delta
    if (j < 0 || j >= pinnedIds.length) return
    const next = [...pinnedIds]
    ;[next[index], next[j]] = [next[j], next[index]]
    setPinnedIds(next)
  }

  const save = async () => {
    if (!current) return
    setBusy(true)
    setMessage(null)
    try {
      const saved = await adminApi.collections.update(
        current.dimension,
        current.value,
        { description, pinned_media_ids: pinnedIds },
        password,
      )
      setDetail(saved)
      setDescription(saved.description)
      setPinnedIds(saved.pinned_ids)
      setMessage('已保存')
    } catch (e) {
      setMessage(`保存失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const removeTag = async (tag: TagWithCount) => {
    if (
      !window.confirm(
        `删除标签"${tag.value}"？会从所有媒体上移除它，对应的合集也随之消失，不可恢复。`,
      )
    ) {
      return
    }
    try {
      await adminApi.tags.remove(tag.id, password)
      if (current?.dimension === tag.dimension && current?.value === tag.value) {
        setCurrent(null)
        setDetail(null)
        setMedia([])
      }
      setMessage(`已删除"${tag.value}"`)
      await loadTags()
    } catch (e) {
      setMessage(`删除失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const confirmMerge = async () => {
    if (!mergeFrom) return
    const target = (tags ?? []).find((t) => t.id === mergeIntoId)
    if (!target) return
    setMergeBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.tags.merge(mergeFrom.id, target.id, password)
      setMessage(
        `已把「${mergeFrom.value}」合并到「${target.value}」：迁入 ${res.moved} 张` +
          (res.deduped > 0 ? `（另有 ${res.deduped} 张本来就有「${target.value}」）` : ''),
      )
      const wasCurrentSource =
        current?.dimension === mergeFrom.dimension && current?.value === mergeFrom.value
      const wasCurrentTarget =
        current?.dimension === target.dimension && current?.value === target.value
      setMergeFrom(null)
      setMergeIntoId(null)
      await loadTags()
      if (wasCurrentSource || wasCurrentTarget) {
        await open({ dimension: target.dimension, value: target.value })
      }
    } catch (e) {
      setMessage(`合并失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setMergeBusy(false)
    }
  }

  const grouped = DIMENSIONS.map((d) => ({
    dimension: d,
    items: (tags ?? []).filter((t) => t.dimension === d && t.count > 0),
  })).filter((g) => g.items.length > 0)

  return (
    <div className="admin-panel">
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}
      <div className="admin-cols">
        <aside className="admin-list">
          <div className="admin-list__title">合集（由标签自动聚合）</div>
          {tags === null ? (
            <div className="state state--small">加载中…</div>
          ) : grouped.length === 0 ? (
            <div className="admin-hint">
              还没有合集。先去"待整理"给图片打标签（比如主题"小猫"、地点"客厅"），有图片的标签会自动变成合集。
            </div>
          ) : (
            grouped.map((g) => (
              <div key={g.dimension} className="admin-list__group">
                <div className="admin-list__dim">{DIMENSION_LABELS[g.dimension]}</div>
                {g.items.map((t) => {
                  const active = current?.dimension === t.dimension && current?.value === t.value
                  return (
                    <div key={t.id} className={`admin-list__row ${active ? 'is-active' : ''}`}>
                      <button
                        type="button"
                        className="admin-list__pick"
                        onClick={() => void open({ dimension: t.dimension, value: t.value })}
                      >
                        <span className="admin-list__name">
                          {t.value}
                          {t.auto && (
                            <span
                              className="adm-badge adm-badge--auto"
                              title="系统自动创建 / 管理的标签"
                            >
                              自动
                            </span>
                          )}
                        </span>
                        <span className="admin-list__count">{t.count} 张</span>
                      </button>
                      <button
                        type="button"
                        className="admin-list__merge"
                        onClick={() => {
                          setMergeFrom(t)
                          setMergeIntoId(null)
                        }}
                        title="合并到同维度的其他标签"
                      >
                        合并
                      </button>
                      <button
                        type="button"
                        className="admin-list__del"
                        onClick={() => void removeTag(t)}
                        title="删除标签"
                      >
                        删除
                      </button>
                    </div>
                  )
                })}
              </div>
            ))
          )}
        </aside>

        <div className="admin-editor">
          {!current ? (
            <div className="state">选一个合集，编辑它的简介和置顶图</div>
          ) : !detail ? (
            <div className="state">加载中…</div>
          ) : (
            <>
              <h3 className="admin-editor__title">
                {DIMENSION_LABELS[detail.dimension]} · {detail.value}
                <span className="admin-hint"> 共 {detail.total} 张</span>
              </h3>

              <label className="admin-label" htmlFor="collection-desc">
                合集简介（显示在浏览者合集页顶部，最多 200 字）
              </label>
              <textarea
                id="collection-desc"
                className="admin-textarea"
                rows={2}
                maxLength={200}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="写一句话介绍这个合集…"
              />

              <div className="admin-label">
                置顶图（最多 {MAX_PINNED} 张，按顺序显示在合集时间轴上方）
              </div>
              <div className="admin-pinned">
                {pinnedIds.length === 0 && (
                  <span className="admin-hint">
                    还没有置顶图，在下面点图片选 2~3 张最有代表性的
                  </span>
                )}
                {pinnedIds.map((id, i) => {
                  const m = lookup.get(id)
                  return (
                    <div key={id} className="admin-pinned__item">
                      {m?.thumb_url ? (
                        <img src={apiUrl(m.thumb_url)} alt="" />
                      ) : (
                        <div className="media-card__placeholder">?</div>
                      )}
                      <span className="admin-pinned__no">{i + 1}</span>
                      <div className="admin-pinned__ops">
                        <button
                          type="button"
                          disabled={i === 0}
                          onClick={() => movePin(i, -1)}
                          title="前移"
                        >
                          ←
                        </button>
                        <button
                          type="button"
                          disabled={i === pinnedIds.length - 1}
                          onClick={() => movePin(i, 1)}
                          title="后移"
                        >
                          →
                        </button>
                        <button type="button" onClick={() => togglePin(id)} title="取消置顶">
                          ×
                        </button>
                      </div>
                    </div>
                  )
                })}
              </div>

              <button
                type="button"
                className="btn btn--primary"
                disabled={busy}
                onClick={() => void save()}
              >
                {busy ? '保存中…' : '保存简介和置顶'}
              </button>

              <div className="admin-label">
                点图片选/取消置顶（共 {media.length} 张
                {detail.total > media.length ? `，只列出前 ${media.length} 张` : ''}）
              </div>
              <div className="admin-pickgrid">
                {media.map((m) => {
                  const idx = pinnedIds.indexOf(m.id)
                  return (
                    <button
                      key={m.id}
                      type="button"
                      className={`admin-pick ${idx >= 0 ? 'is-pinned' : ''}`}
                      onClick={() => togglePin(m.id)}
                      title={idx >= 0 ? '点击取消置顶' : '点击置顶'}
                    >
                      {m.thumb_url ? (
                        <img src={apiUrl(m.thumb_url)} alt="" loading="lazy" />
                      ) : (
                        <div className="media-card__placeholder">无图</div>
                      )}
                      {idx >= 0 && <span className="admin-pick__badge">{idx + 1}</span>}
                    </button>
                  )
                })}
              </div>
            </>
          )}
        </div>
      </div>

      {mergeFrom && (
        <div
          className="adm-merge-mask"
          onClick={() => {
            if (!mergeBusy) {
              setMergeFrom(null)
              setMergeIntoId(null)
            }
          }}
        >
          <div
            className="adm-merge glass"
            role="dialog"
            aria-modal="true"
            aria-label="合并标签"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 className="adm-merge__title">合并{DIMENSION_LABELS[mergeFrom.dimension]}标签</h3>
            <p className="adm-merge__desc">
              把「<b>{mergeFrom.value}</b>」（{mergeFrom.count} 张）并入下面选中的主标签，然后删除「
              {mergeFrom.value}」。合集简介和置顶也会跟着迁过去。
            </p>
            {(tags ?? []).filter(
              (t) => t.dimension === mergeFrom.dimension && t.id !== mergeFrom.id,
            ).length === 0 ? (
              <div className="admin-hint adm-merge__empty">
                这个维度还没有其他标签可以合并。先去「待整理」或「自动打标」给图片打上几个标签。
              </div>
            ) : (
              <div className="adm-merge__list">
                {(tags ?? [])
                  .filter((t) => t.dimension === mergeFrom.dimension && t.id !== mergeFrom.id)
                  .map((t) => (
                    <button
                      key={t.id}
                      type="button"
                      className={`adm-merge__opt ${mergeIntoId === t.id ? 'is-active' : ''}`}
                      onClick={() => setMergeIntoId(t.id)}
                      aria-pressed={mergeIntoId === t.id}
                    >
                      <span className="admin-list__name">
                        {t.value}
                        {t.auto && <span className="adm-badge adm-badge--auto">自动</span>}
                      </span>
                      <span className="admin-list__count">{t.count} 张</span>
                    </button>
                  ))}
              </div>
            )}
            <div className="adm-merge__foot">
              <button
                type="button"
                className="btn btn--small"
                disabled={mergeBusy}
                onClick={() => {
                  setMergeFrom(null)
                  setMergeIntoId(null)
                }}
              >
                取消
              </button>
              <button
                type="button"
                className="btn btn--small btn--primary"
                disabled={mergeIntoId === null || mergeBusy}
                onClick={() => void confirmMerge()}
              >
                {mergeBusy
                  ? '合并中…'
                  : mergeIntoId !== null
                    ? `合并到「${(tags ?? []).find((t) => t.id === mergeIntoId)?.value ?? ''}」`
                    : '先选择主标签'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
