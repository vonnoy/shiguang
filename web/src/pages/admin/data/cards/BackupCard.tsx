// 备份与恢复卡片：立即备份 / 导入 .sgbackup / 逐份下载、恢复、删除。
// 恢复与导入都需要重启服务才生效（后端把备份暂存起来，下次启动在打开数据库前替换）。
import type { RefObject } from 'react'
import { adminApi } from '../../../../api/admin'
import type { BackupFileInfo } from '../../../../api/types'
import { formatBytes } from '../../../../format'
import { formatClock } from '../helpers'

interface BackupCardProps {
  backups: BackupFileInfo[] | null
  busy: boolean
  /** 「导入备份文件…」隐藏 input 的引用（点按钮时触发它的 click） */
  importRef: RefObject<HTMLInputElement | null>
  onCreateBackup: () => void
  onImportBackup: (file: File) => void
  onRestoreBackup: (name: string) => void
  onRemoveBackup: (name: string) => void
}

export function BackupCard({
  backups,
  busy,
  importRef,
  onCreateBackup,
  onImportBackup,
  onRestoreBackup,
  onRemoveBackup,
}: BackupCardProps) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">备份与恢复</span>
        <span className="admin-card__head-right adm-badge">{backups?.length ?? 0} 份</span>
      </div>
      <p className="admin-hint data-backup-hint">
        备份包含 SQLite
        数据库、地点映射、自签证书与回收站文件；原照片/上传目录请按需另行备份。导入或恢复后需重启服务生效。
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
                <span className="backup-row__name" title={b.name}>
                  {b.name}
                </span>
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
  )
}
