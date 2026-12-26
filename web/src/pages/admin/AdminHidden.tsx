import { useCallback, useEffect, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import type { HiddenGroup, HiddenItem } from '../../api/types'
import { formatDateTime } from '../../format'

const REASON_LABELS: Record<string, string> = {
  duplicate: '重复',
  ugly: '不好看',
  private: '不想让某人看到',
}

const REASON_HINTS: Record<string, string> = {
  duplicate: '和别的照片差不多',
  ugly: '拍糊了、表情不好……',
  private: '不想让某台设备上的人看到',
}

/**
 * 后台「被隐藏」：按原因分组，以表格列出每台设备隐藏的照片。
 * - 恢复：删掉那条隐藏记录，那台设备马上又能看到
 * - 删除原文件：数据库记录 + 原文件 + 缩略图一起删掉（所有设备都看不到了，帖子里的引用也会解除）
 */
export function AdminHidden({ password }: { password: string }) {
  const [groups, setGroups] = useState<HiddenGroup[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const load = useCallback(async () => {
    try {
      const data = await adminApi.hidden.list(password)
      setGroups(data)
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [password])

  useEffect(() => {
    void load()
  }, [load])

  const restore = async (item: HiddenItem) => {
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.hidden.restore(item.viewer_id, item.media.id, password)
      setMessage('已恢复显示')
      await load()
    } catch (e) {
      setMessage(`恢复失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const hardDelete = async (item: HiddenItem) => {
    if (
      !window.confirm(
        '移入回收站？这张照片会从所有设备上消失，原文件移到回收站保留 30 天（可在「数据」页恢复），之后才彻底删除。',
      )
    ) {
      return
    }
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.media.remove(item.media.id, password)
      setMessage('已移入回收站（「数据」页可恢复）')
      await load()
    } catch (e) {
      setMessage(`删除失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const total = (groups ?? []).reduce((n, g) => n + g.items.length, 0)

  return (
    <div className="admin-panel admin-panel--wide">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}
      <div className="adm-tip glass">
        浏览者长按（或右键）照片选"不再显示这张"后会出现在这里，按原因分组。隐藏只影响那台设备，原文件还在；
        <b>恢复</b>让那台设备重新看到，<b>移入回收站</b>会从所有设备上移除（30
        天内可在「数据」页恢复）。
      </div>

      {groups === null ? (
        <div className="state">加载中…</div>
      ) : total === 0 ? (
        <div className="admin-card glass">
          <div className="admin-empty">还没有人隐藏过任何照片</div>
        </div>
      ) : (
        groups.map((group) => (
          <section key={group.reason} className="admin-card glass hidden-group">
            <div className="admin-card__head">
              <span className="admin-card__title">
                {REASON_LABELS[group.reason] ?? group.reason}
              </span>
              <span className="adm-badge">{group.items.length} 条</span>
              {REASON_HINTS[group.reason] && (
                <span className="admin-hint">{REASON_HINTS[group.reason]}</span>
              )}
            </div>
            <div className="adm-table adm-table--hidden">
              <div className="adm-table__head">
                <span>照片</span>
                <span>所在设备</span>
                <span>隐藏时间</span>
                <span>操作</span>
              </div>
              {group.items.map((item) => (
                <div key={`${item.viewer_id}-${item.media.id}`} className="adm-row adm-row--static">
                  <span className="adm-cell-title">
                    <span className="adm-thumb adm-thumb--wide">
                      {item.media.thumb_url ? (
                        <img src={apiUrl(item.media.thumb_url)} alt="" loading="lazy" />
                      ) : null}
                    </span>
                    <span className="adm-cell-text">
                      <span className="adm-ellipsis">媒体 #{item.media.id}</span>
                      <span className="adm-sub">
                        {item.media.kind === 'video' ? '视频' : '照片'}
                      </span>
                    </span>
                  </span>
                  <span
                    className="adm-cell-muted"
                    data-label="设备"
                    title={`设备标识：${item.viewer_id}`}
                  >
                    {item.viewer_id.slice(0, 8)}
                  </span>
                  <span className="adm-cell-muted" data-label="隐藏时间">
                    {formatDateTime(item.hidden_at)}
                  </span>
                  <span className="adm-cell-ops">
                    <button
                      type="button"
                      className="btn btn--small"
                      disabled={busy}
                      onClick={() => void restore(item)}
                    >
                      恢复
                    </button>
                    <button
                      type="button"
                      className="btn btn--small btn--danger"
                      disabled={busy}
                      onClick={() => void hardDelete(item)}
                    >
                      移入回收站
                    </button>
                  </span>
                </div>
              ))}
            </div>
          </section>
        ))
      )}
    </div>
  )
}
