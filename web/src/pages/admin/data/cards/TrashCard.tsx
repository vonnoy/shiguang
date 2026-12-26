// 回收站卡片：软删除的媒体（原文件被移到 data/trash），在保留期内可恢复或彻底删除。
import { apiUrl } from '../../../../api/client'
import type { TrashItem } from '../../../../api/types'
import { formatClock } from '../helpers'

interface TrashCardProps {
  trash: TrashItem[] | null
  /** 回收站保留天数（只用于空状态文案） */
  trashDays: number
  busy: boolean
  onRestoreTrash: (item: TrashItem) => void
  onPurgeTrash: (item: TrashItem) => void
  onEmptyTrash: () => void
}

export function TrashCard({
  trash,
  trashDays,
  busy,
  onRestoreTrash,
  onPurgeTrash,
  onEmptyTrash,
}: TrashCardProps) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">回收站</span>
        <span className="admin-card__head-right">
          <span className="adm-badge">{trash?.length ?? 0} 条</span>
          {trash && trash.length > 0 && (
            <button
              type="button"
              className="btn btn--small btn--danger data-trash-empty"
              disabled={busy}
              onClick={() => onEmptyTrash()}
            >
              清空回收站
            </button>
          )}
        </span>
      </div>
      {trash === null ? (
        <div className="admin-empty">加载中…</div>
      ) : trash.length === 0 ? (
        <div className="admin-empty">
          回收站是空的。在「被隐藏」或媒体详情里删除的媒体会先移到这里，{trashDays} 天内可恢复。
        </div>
      ) : (
        <div className="trash-grid">
          {trash.map((t) => (
            <div key={t.id} className="trash-item">
              <div className="trash-item__thumb">
                {t.thumb_url ? (
                  <img src={apiUrl(t.thumb_url)} alt="" loading="lazy" />
                ) : (
                  <div className="media-card__placeholder">无图</div>
                )}
                <span className="trash-item__days">
                  {t.days_left > 0 ? `还剩 ${t.days_left} 天` : '即将清理'}
                </span>
              </div>
              <div className="trash-item__info">
                <div className="trash-item__path" title={t.path}>
                  {t.path}
                </div>
                <div className="trash-item__sub">
                  {formatClock(t.deleted_at)} 移入
                  {!t.has_file && <span className="trash-item__warn"> · 原文件不在回收站</span>}
                </div>
              </div>
              <div className="trash-item__ops">
                <button
                  type="button"
                  className="btn btn--small btn--primary"
                  disabled={busy}
                  onClick={() => onRestoreTrash(t)}
                >
                  恢复
                </button>
                <button
                  type="button"
                  className="btn btn--small btn--danger"
                  disabled={busy}
                  onClick={() => onPurgeTrash(t)}
                >
                  彻底删除
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}
