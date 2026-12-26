// 相似照片卡片：按感知哈希（dHash）分组的相似组，勾选后批量移入回收站（默认保留第一张）。
// 勾选状态 similarSelected 由 AdminData 持有（key 是分组哈希，value 是选中的媒体 id 列表）。
import { apiUrl } from '../../../../api/client'
import type { SimilarGroup } from '../../../../api/types'

interface SimilarCardProps {
  similar: SimilarGroup[] | null
  similarSelected: Record<string, number[]>
  /** 所有分组里勾选的媒体总数（0 时不显示「移入回收站」按钮） */
  similarCount: number
  busy: boolean
  onToggleSimilar: (hash: string, id: number) => void
  onTrashSimilar: () => void
}

export function SimilarCard({
  similar,
  similarSelected,
  similarCount,
  busy,
  onToggleSimilar,
  onTrashSimilar,
}: SimilarCardProps) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">相似照片</span>
        <span className="admin-card__head-right">
          <span className="adm-badge">{similar?.length ?? 0} 组</span>
          {similarCount > 0 && (
            <button
              type="button"
              className="btn btn--small btn--danger"
              disabled={busy}
              onClick={() => onTrashSimilar()}
            >
              移入回收站（{similarCount}）
            </button>
          )}
        </span>
      </div>
      {similar === null ? (
        <div className="admin-empty">加载中…</div>
      ) : similar.length === 0 ? (
        <div className="admin-empty">
          没有发现明显相似的照片（基于感知哈希，首次扫描会自动计算）。
        </div>
      ) : (
        <div className="similar-groups">
          {similar.map((g) => (
            <div key={g.hash} className="similar-group">
              <div className="dup-group__head">
                <span className="adm-badge">{g.count} 张相似</span>
                <span className="dup-group__meta">
                  点击照片勾选要移入回收站的项，默认保留第一张
                </span>
              </div>
              <div className="similar-group__items">
                {g.items.map((m) => {
                  const selected = (similarSelected[g.hash] ?? []).includes(m.id)
                  return (
                    <button
                      key={m.id}
                      type="button"
                      className={`similar-item ${selected ? 'is-selected' : ''}`}
                      onClick={() => onToggleSimilar(g.hash, m.id)}
                      aria-pressed={selected}
                      title={selected ? `取消选择 #${m.id}` : `选择 #${m.id} 移入回收站`}
                    >
                      {m.thumb_url ? (
                        <img src={apiUrl(m.thumb_url)} alt="" loading="lazy" />
                      ) : (
                        <span className="media-card__placeholder">无图</span>
                      )}
                      <span className="similar-item__check" aria-hidden="true">
                        {selected ? '✓' : ''}
                      </span>
                    </button>
                  )
                })}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}
