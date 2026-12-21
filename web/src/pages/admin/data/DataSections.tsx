import type { RefObject } from 'react'

import { Link } from 'react-router-dom'
import { adminApi } from '../../../api/admin'
import { apiUrl } from '../../../api/client'
import type {
  BackupFileInfo,
  DuplicateGroup,
  HealthOverview,
  MissingItem,
  SimilarGroup,
  TrashItem,
} from '../../../api/types'
import { formatBytes, formatClock } from './helpers'

export interface DataSectionsProps {
  health: HealthOverview | null
  missing: MissingItem[] | null
  trash: TrashItem[] | null
  backups: BackupFileInfo[] | null
  duplicates: DuplicateGroup[] | null
  similar: SimilarGroup[] | null
  similarSelected: Record<string, number[]>
  similarCount: number
  qrs: Record<string, string>
  error: string | null
  message: string | null
  busy: boolean
  scanning: boolean
  importRef: RefObject<HTMLInputElement | null>
  setMessage: (m: string | null) => void
  onRescan: () => void
  onRefresh: () => void
  onCreateBackup: () => void
  onRestoreBackup: (name: string) => void
  onRemoveBackup: (name: string) => void
  onImportBackup: (file: File) => void
  onToggleSimilar: (hash: string, id: number) => void
  onTrashSimilar: () => void
  onRelocateMissing: (item: MissingItem, file: File) => void
  onRemoveMissing: (item: MissingItem) => void
  onRestoreTrash: (item: TrashItem) => void
  onPurgeTrash: (item: TrashItem) => void
  onEmptyTrash: () => void
}

/** 后台「数据」页全部卡片与表格渲染（状态与动作由 AdminData 传入）。 */
export function AdminDataSections({
  health,
  missing,
  trash,
  backups,
  duplicates,
  similar,
  similarSelected,
  similarCount,
  qrs,
  error,
  message,
  busy,
  scanning,
  importRef,
  setMessage,
  onRescan,
  onRefresh,
  onCreateBackup,
  onRestoreBackup,
  onRemoveBackup,
  onImportBackup,
  onToggleSimilar,
  onTrashSimilar,
  onRelocateMissing,
  onRemoveMissing,
  onRestoreTrash,
  onPurgeTrash,
  onEmptyTrash,
}: DataSectionsProps) {
  return (
    <div className="admin-panel admin-panel--wide">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}

      {health && (
        <div className="data-stats">
          <div className="data-stat">
            <span className="data-stat__num">{health.total}</span>
            <span className="data-stat__label">媒体总数</span>
          </div>
          <div className={`data-stat ${health.missing > 0 ? 'is-warn' : ''}`}>
            <span className="data-stat__num">{health.missing}</span>
            <span className="data-stat__label">缺失文件</span>
          </div>
          <div className={`data-stat ${health.no_thumb > 0 ? 'is-warn' : ''}`}>
            <span className="data-stat__num">{health.no_thumb}</span>
            <span className="data-stat__label">无缩略图</span>
          </div>
          <div className="data-stat">
            <span className="data-stat__num">{health.pending_auto_tag}</span>
            <span className="data-stat__label">待自动打标</span>
          </div>
          <div className="data-stat">
            <span className="data-stat__num">{health.trash_count}</span>
            <span className="data-stat__label">回收站（保留 {health.trash_days} 天）</span>
          </div>
          <div className="data-stat">
            <span className="data-stat__num data-stat__num--sm">{formatBytes(health.data_dir_bytes)}</span>
            <span className="data-stat__label">
              数据占用 · 代理 {formatBytes(health.proxies_bytes)}
              {health.proxy_max_bytes > 0 ? ' / ' + formatBytes(health.proxy_max_bytes) : ''} · 回收站{' '}
              {formatBytes(health.trash_bytes)} · 备份 {formatBytes(health.backups_bytes)}
            </span>
          </div>
          <div className="data-stat">
            <span className="data-stat__num data-stat__num--sm">{formatBytes(health.disk_free_bytes)}</span>
            <span className="data-stat__label">磁盘剩余空间</span>
          </div>
        </div>
      )}

      <div className="admin-toolbar data-toolbar">
        <button type="button" className="btn btn--small btn--primary" disabled={scanning} onClick={() => onRescan()}>
          {scanning ? '扫描中…' : '重新扫描'}
        </button>
        <button type="button" className="btn btn--small" disabled={busy || scanning} onClick={() => onRefresh()}>
          刷新
        </button>
        <span className="admin-hint">
          重新扫描会重试没生成缩略图的照片，并重新检查缺失文件（库里有、磁盘上找不到）。
        </span>
      </div>

      {/* 手机访问 */}
      {health && (
        <section className="admin-card glass">
          <div className="admin-card__head">
            <span className="admin-card__title">手机访问二维码</span>
          </div>
          {health.lan_urls.length === 0 ? (
            <div className="admin-empty">未检测到局域网地址；请确认本机已连接家庭网络。</div>
          ) : (
            <div className="qr-grid">
              {health.lan_urls.map((url) => (
                <div key={url} className="qr-card">
                  {qrs[url] ? <img src={qrs[url]} alt={`${url} 二维码`} /> : <div className="qr-card__loading">生成中…</div>}
                  <a className="qr-card__url" href={url} target="_blank" rel="noreferrer">
                    {url}
                  </a>
                </div>
              ))}
            </div>
          )}
          <p className="admin-hint">HTTPS 地址使用自签证书，手机首次访问需要信任证书；HTTP 地址可直接访问。</p>
        </section>
      )}

      {/* 相似照片 */}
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
          <div className="admin-empty">没有发现明显相似的照片（基于感知哈希，首次扫描会自动计算）。</div>
        ) : (
          <div className="similar-groups">
            {similar.map((g) => (
              <div key={g.hash} className="similar-group">
                <div className="dup-group__head">
                  <span className="adm-badge">{g.count} 张相似</span>
                  <span className="dup-group__meta">点击照片勾选要移入回收站的项，默认保留第一张</span>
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

      {/* 备份与恢复 */}
      <section className="admin-card glass">
        <div className="admin-card__head">
          <span className="admin-card__title">备份与恢复</span>
          <span className="admin-card__head-right adm-badge">{backups?.length ?? 0} 份</span>
        </div>
        <p className="admin-hint data-backup-hint">
          备份包含 SQLite 数据库、地点映射、自签证书与回收站文件；原照片/上传目录请按需另行备份。导入或恢复后需重启服务生效。
        </p>
        <div className="admin-toolbar data-toolbar">
          <button
            type="button"
            className="btn btn--small btn--primary"
            disabled={busy}
            onClick={() => onCreateBackup()}
          >
            立即备份
          </button>
          <button
            type="button"
            className="btn btn--small"
            disabled={busy}
            onClick={() => importRef.current?.click()}
          >
            导入备份文件…
          </button>
          <input
            ref={importRef}
            type="file"
            accept=".sgbackup"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0]
              if (
                f &&
                window.confirm(
                  '导入备份「' + f.name + '」？当前数据会在重启前保留副本，重启服务后完成恢复。',
                )
              ) {
                onImportBackup(f)
              }
            }}
          />
        </div>
        {backups === null ? (
          <div className="admin-empty">加载中…</div>
        ) : backups.length === 0 ? (
          <div className="admin-empty">还没有备份。服务会按间隔自动备份，也可以点「立即备份」。</div>
        ) : (
          <div className="backup-list">
            {backups.map((b) => (
              <div key={b.name} className="backup-row">
                <div className="backup-row__info">
                  <span className="backup-row__name" title={b.name}>{b.name}</span>
                  <span className="backup-row__meta">
                    {formatClock(b.created_at)} · {formatBytes(b.size)}
                  </span>
                </div>
                <div className="backup-row__ops">
                  <a
                    className="btn btn--small"
                    href={adminApi.backups.downloadUrl(b.name)}
                    download={b.name}
                  >
                    下载
                  </a>
                  <button
                    type="button"
                    className="btn btn--small"
                    disabled={busy}
                    onClick={() => onRestoreBackup(b.name)}
                  >
                    恢复
                  </button>
                  <button
                    type="button"
                    className="btn btn--small btn--danger"
                    disabled={busy}
                    onClick={() => onRemoveBackup(b.name)}
                  >
                    删除
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 重复内容 */}
      <section className="admin-card glass">
        <div className="admin-card__head">
          <span className="admin-card__title">重复内容</span>
          <span className="admin-card__head-right adm-badge">{duplicates?.length ?? 0} 组</span>
        </div>
        {duplicates === null ? (
          <div className="admin-empty">加载中…</div>
        ) : duplicates.length === 0 ? (
          <div className="admin-empty">没有发现内容完全相同的媒体（扫描和上传都会计算 SHA-256）。</div>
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

      {/* 缺失文件 */}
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

      {/* 回收站 */}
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
            回收站是空的。在「被隐藏」或媒体详情里删除的媒体会先移到这里，{health?.trash_days ?? 30} 天内可恢复。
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
    </div>
  )
}
