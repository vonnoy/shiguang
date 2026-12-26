// 缺失文件卡片：库里有记录、磁盘上却找不到原件（例如整理文件夹时改名/移动了）。
// 可以「重新定位」（选一个新位置的同名文件，后端按大小/哈希校验后更新路径）或移除记录。
import { apiUrl } from '../../../../api/client'
import type { MissingItem } from '../../../../api/types'
import { formatClock } from '../helpers'

interface MissingCardProps {
  missing: MissingItem[] | null
  busy: boolean
  onRelocateMissing: (item: MissingItem, file: File) => void
  onRemoveMissing: (item: MissingItem) => void
}

export function MissingCard({
  missing,
  busy,
  onRelocateMissing,
  onRemoveMissing,
}: MissingCardProps) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">缺失文件</span>
        <span className="admin-card__head-right adm-badge">{missing?.length ?? 0} 条</span>
      </div>
      {missing === null ? (
        <div className="admin-empty">加载中…</div>
      ) : missing.length === 0 ? (
        <div className="admin-empty">没有缺失文件，库里的媒体都能在磁盘上找到。</div>
      ) : (
        <div className="adm-table adm-table--missing">
          <div className="adm-table__head">
            <span>媒体</span>
            <span>原路径</span>
            <span>发现时间</span>
            <span>操作</span>
          </div>
          {missing.map((m) => (
            <div key={m.id} className="adm-row adm-row--static">
              <span className="adm-cell-title">
                <span className="adm-thumb">
                  {m.thumb_url ? <img src={apiUrl(m.thumb_url)} alt="" loading="lazy" /> : null}
                </span>
                <span className="adm-cell-text">
                  <span className="adm-ellipsis">#{m.id}</span>
                  <span className="adm-sub">{formatClock(m.taken_at)}</span>
                </span>
              </span>
              <span className="adm-cell-muted adm-ellipsis" data-label="原路径" title={m.path}>
                {m.path}
              </span>
              <span className="adm-cell-muted" data-label="发现时间">
                {m.missing_at ? formatClock(m.missing_at) : '—'}
              </span>
              <span className="adm-cell-ops">
                <label className={`btn btn--small ${busy ? 'is-disabled' : ''}`}>
                  重新定位…
                  <input
                    type="file"
                    hidden
                    disabled={busy}
                    onChange={(e) => {
                      const f = e.target.files?.[0]
                      if (f) onRelocateMissing(m, f)
                      // 清空 value：允许用户重复选择同一个文件（否则第二次选它不触发 change）
                      e.target.value = ''
                    }}
                  />
                </label>
                <button
                  type="button"
                  className="btn btn--small btn--danger"
                  disabled={busy}
                  onClick={() => onRemoveMissing(m)}
                >
                  移除记录
                </button>
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}
