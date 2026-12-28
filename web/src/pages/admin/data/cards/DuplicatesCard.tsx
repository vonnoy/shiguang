// 重复内容卡片：按 SHA-256 内容哈希分组的完全重复文件（扫描和上传都会计算哈希）。
// 只做展示与跳转，不提供一键删除——删哪份由用户自己进详情决定。
import { Link } from 'react-router-dom'
import { apiUrl } from '../../../../api/client'
import type { DuplicateGroup } from '../../../../api/types'
import { formatBytes } from '../../../../format'

export function DuplicatesCard({ duplicates }: { duplicates: DuplicateGroup[] | null }) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">重复内容</span>
        <span className="admin-card__head-right adm-badge">{duplicates?.length ?? 0} 组</span>
      </div>
      {duplicates === null ? (
        <div className="admin-empty">加载中…</div>
      ) : duplicates.length === 0 ? (
        <div className="admin-empty">
          没有发现内容完全相同的媒体（扫描和上传都会计算 SHA-256）。
        </div>
      ) : (
        <div className="dup-groups">
          {duplicates.map((g) => (
            <div key={g.hash} className="dup-group">
              <div className="dup-group__head">
                <span className="adm-badge">{g.count} 份</span>
                <span className="dup-group__meta">
                  单个 {formatBytes(g.size)} · 可节省 {formatBytes(g.size * (g.count - 1))} · 哈希{' '}
                  {g.hash.slice(0, 12)}…
                </span>
              </div>
              <div className="dup-group__items">
                {g.items.map((m) => (
                  <Link key={m.id} to={'/media/' + m.id} className="dup-item" title={'#' + m.id}>
                    {m.thumb_url ? (
                      <img src={apiUrl(m.thumb_url)} alt="" loading="lazy" />
                    ) : (
                      <span className="media-card__placeholder">无图</span>
                    )}
                    <span className="dup-item__id">#{m.id}</span>
                  </Link>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}
