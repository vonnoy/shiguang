import { useCallback, useEffect, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import type { AdminQueueItem, Dimension, QueueDay, TagBrief, TagWithCount } from '../../api/types'
import { formatDuration } from '../../components/MediaCard'
import { DIMENSION_LABELS, DIMENSIONS } from '../../dimensions'

function formatDay(day: QueueDay): string {
  const [y, m, d] = day.date.split('-').map(Number)
  const week = ['日', '一', '二', '三', '四', '五', '六'][new Date(y, m - 1, d).getDay()]
  return `${y}年${m}月${d}日 星期${week}`
}

/**
 * 整理者后台 → 待整理队列：
 * 未整理的媒体按天分组；点选图片（多选）→ 选维度 → 点已有标签或输入新标签 → 批量打标（自动标为已整理）。
 */
export function AdminQueue({ password }: { password: string }) {
  const [days, setDays] = useState<QueueDay[] | null>(null)
  const [tags, setTags] = useState<TagWithCount[]>([])
  const [error, setError] = useState<string | null>(null)
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [dimension, setDimension] = useState<Dimension>('subject')
  const [newValue, setNewValue] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      const [q, t] = await Promise.all([
        adminApi.queue.list(20, password),
        adminApi.tags.list(password),
      ])
      setDays(q)
      setTags(t)
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [password])

  useEffect(() => {
    void load()
  }, [load])

  const toggle = (id: number) => {
    setSelected((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const applyTag = async (tag: { dimension: Dimension; value: string }) => {
    if (selected.size === 0) {
      setMessage('先点选要打标的图片，再点标签')
      return
    }
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.media.batchTag({ media_ids: [...selected], add: [tag] }, password)
      const already = res.media_count - res.added
      setMessage(
        `已给 ${res.media_count} 张打上"${tag.value}"` +
          (already > 0 ? `（其中 ${already} 张本来就有这个标签）` : ''),
      )
      setSelected(new Set())
      setNewValue('')
      await load()
    } catch (e) {
      setMessage(`打标失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const markReviewed = async () => {
    if (selected.size === 0) {
      setMessage('先点选要标记的图片，再点"标为已整理"')
      return
    }
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.media.batchTag(
        { media_ids: [...selected], mark_reviewed: true },
        password,
      )
      setMessage(`已把 ${res.media_count} 张标为已整理`)
      setSelected(new Set())
      await load()
    } catch (e) {
      setMessage(`操作失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const markDayReviewed = async (day: QueueDay) => {
    if (day.items.length === 0) return
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.media.batchTag(
        { media_ids: day.items.map((i) => i.id), mark_reviewed: true },
        password,
      )
      setMessage(`已把 ${formatDay(day)} 的 ${res.media_count} 张全部标为已整理`)
      setSelected(new Set())
      await load()
    } catch (e) {
      setMessage(`操作失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const removeTag = async (item: AdminQueueItem, tag: TagBrief) => {
    setMessage(null)
    try {
      await adminApi.media.batchTag(
        {
          media_ids: [item.id],
          remove: [{ dimension: tag.dimension, value: tag.value }],
          mark_reviewed: false,
        },
        password,
      )
      await load()
    } catch (e) {
      setMessage(`移除失败：${e instanceof Error ? e.message : String(e)}`)
    }
  }

  const createAndApply = () => {
    const v = newValue.trim()
    if (!v) {
      setMessage('先输入标签名')
      return
    }
    void applyTag({ dimension, value: v })
  }

  const dimTags = tags.filter((t) => t.dimension === dimension)

  return (
    <div className="admin-panel">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}

      <div className="admin-toolbar">
        <div className="admin-toolbar__row">
          <span className="admin-selected">
            已选 <b>{selected.size}</b> 张
            {selected.size > 0 && (
              <button type="button" className="link-btn" onClick={() => setSelected(new Set())}>
                清空
              </button>
            )}
          </span>
          <button
            type="button"
            className="btn btn--small"
            disabled={busy || selected.size === 0}
            onClick={() => void markReviewed()}
            title="不打新标签，直接移出待整理队列（适合确认自动标签没问题时）"
          >
            标为已整理
          </button>
          <div className="admin-dims">
            {DIMENSIONS.map((d) => (
              <button
                key={d}
                type="button"
                className={`chip ${dimension === d ? 'chip--primary' : ''}`}
                onClick={() => setDimension(d)}
              >
                {DIMENSION_LABELS[d]}
              </button>
            ))}
          </div>
          <div className="admin-newtag">
            <input
              value={newValue}
              onChange={(e) => setNewValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') createAndApply()
              }}
              placeholder={`新建${DIMENSION_LABELS[dimension]}标签，如"客厅"`}
              maxLength={40}
            />
            <button
              type="button"
              className="btn btn--primary"
              disabled={busy}
              onClick={createAndApply}
            >
              新建并打标
            </button>
          </div>
        </div>
        <div className="admin-tagchips">
          <span className="admin-hint">点标签直接打给选中的图片：</span>
          {dimTags.map((t) => (
            <button
              key={t.id}
              type="button"
              className="chip tag-chip"
              disabled={busy}
              onClick={() => void applyTag({ dimension: t.dimension, value: t.value })}
            >
              {t.value}
              <span className="tag-chip__count">{t.count}</span>
            </button>
          ))}
          {dimTags.length === 0 && (
            <span className="admin-hint">
              还没有{DIMENSION_LABELS[dimension]}标签，上面输入一个名字回车就会创建并打给选中的图片
            </span>
          )}
        </div>
      </div>

      {days === null ? (
        <div className="state">加载中…</div>
      ) : days.length === 0 ? (
        <div className="state">待整理队列空了，全部整理完了</div>
      ) : (
        days.map((day) => (
          <section key={day.date} className="queue-day">
            <div className="queue-day__head">
              <h3>{formatDay(day)}</h3>
              <span>{day.items.length} 张待整理</span>
              <button
                type="button"
                className="btn btn--small queue-day__confirm"
                disabled={busy}
                onClick={() => void markDayReviewed(day)}
                title="这一天剩下的照片不打新标签，直接移出待整理队列"
              >
                本日全部已整理
              </button>
            </div>
            <div className="queue-grid">
              {day.items.map((item) => {
                const isSelected = selected.has(item.id)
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
                      <span className="queue-item__check">{isSelected ? '✓' : ''}</span>
                      {item.kind === 'video' && (
                        <span className="media-card__badge">
                          {formatDuration(item.duration_ms)}
                        </span>
                      )}
                    </button>
                    {item.tags.length > 0 && (
                      <div className="queue-item__tags">
                        {item.tags.map((tag) => (
                          <span key={tag.id} className="mini-tag">
                            {tag.value}
                            <button
                              type="button"
                              onClick={() => void removeTag(item, tag)}
                              aria-label={`移除标签 ${tag.value}`}
                            >
                              ×
                            </button>
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                )
              })}
            </div>
          </section>
        ))
      )}
    </div>
  )
}
