import { useCallback, useEffect, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import type { AdminAutoCollection } from '../../api/types'

const KIND_LABELS: Record<string, string> = {
  location_month: '同月同地点',
  event: '事件簇',
}

/**
 * 后台「自动合集」tab：系统按标签聚类出的自动合集。
 * - 固定：即使之后标签拆了/数量不够了也保留这个合集
 * - 忽略：浏览者的"自动生成"区不再展示它（后台仍可见，可随时取消）
 */
export function AdminAuto({ password }: { password: string }) {
  const [list, setList] = useState<AdminAutoCollection[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const load = useCallback(async () => {
    try {
      const data = await adminApi.autoCollections.list(password)
      setList(data)
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [password])

  useEffect(() => {
    void load()
  }, [load])

  const flag = async (item: AdminAutoCollection, field: 'pin' | 'ignore', value: boolean) => {
    setBusy(true)
    setMessage(null)
    try {
      if (field === 'pin') {
        await adminApi.autoCollections.setPin(item.id, value, password)
      } else {
        await adminApi.autoCollections.setIgnore(item.id, value, password)
      }
      setMessage(
        field === 'pin'
          ? value
            ? `已固定「${item.label}」`
            : `已取消固定「${item.label}」`
          : value
            ? `已忽略「${item.label}」，浏览者看不到它了`
            : `已取消忽略「${item.label}」`,
      )
      await load()
    } catch (e) {
      setMessage(`操作失败：${e instanceof Error ? e.message : String(e)}`)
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
      <div className="adm-tip glass">
        系统根据标签自动整理的合集：同一地点同一个月 ≥ 3 张 →「同月同地点」；同一个事件标签下 ≥ 3 张
        → 「事件簇」。<b>固定</b>后条件不再满足也保留，<b>忽略</b>后浏览者看不到。
      </div>

      {list === null ? (
        <div className="state">加载中…</div>
      ) : list.length === 0 ? (
        <div className="admin-card glass">
          <div className="admin-empty">
            还没有自动合集。先给至少 3 张照片打上同一个地点标签或事件标签。
          </div>
        </div>
      ) : (
        <div className="admin-card glass">
          <div className="adm-table adm-table--auto">
            <div className="adm-table__head">
              <span>合集</span>
              <span>类型</span>
              <span className="adm-col-count">数量</span>
              <span>状态</span>
              <span>操作</span>
            </div>
            {list.map((item) => (
              <div
                key={item.id}
                className={`adm-row adm-row--static ${item.ignored ? 'is-dim' : ''}`}
              >
                <span className="adm-cell-title">
                  <span className="adm-thumb adm-thumb--wide">
                    {item.cover?.thumb_url ? (
                      <img src={apiUrl(item.cover.thumb_url)} alt="" loading="lazy" />
                    ) : null}
                  </span>
                  <span className="adm-cell-text">
                    <span className="adm-ellipsis">{item.label}</span>
                    <span className="adm-sub adm-ellipsis">{item.description}</span>
                  </span>
                </span>
                <span className="adm-cell-muted" data-label="类型">
                  <span className="adm-badge">{KIND_LABELS[item.kind] ?? item.kind}</span>
                </span>
                <span className="adm-col-count" data-label="数量">
                  {item.count} 张
                </span>
                <span className="adm-cell-status" data-label="状态">
                  {item.pinned ? (
                    <span className="status-badge status-badge--featured">已固定</span>
                  ) : (
                    <span className="status-badge status-badge--draft">自动</span>
                  )}
                  {item.ignored && (
                    <span className="status-badge status-badge--danger">已忽略</span>
                  )}
                </span>
                <span className="adm-cell-ops">
                  <button
                    type="button"
                    className={`btn btn--small ${item.pinned ? 'btn--featured' : ''}`}
                    disabled={busy}
                    onClick={() => void flag(item, 'pin', !item.pinned)}
                  >
                    {item.pinned ? '取消固定' : '固定'}
                  </button>
                  <button
                    type="button"
                    className={`btn btn--small ${item.ignored ? 'btn--danger' : ''}`}
                    disabled={busy}
                    onClick={() => void flag(item, 'ignore', !item.ignored)}
                  >
                    {item.ignored ? '取消忽略' : '忽略'}
                  </button>
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
