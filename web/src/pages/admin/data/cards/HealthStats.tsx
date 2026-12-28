// 数据页顶部统计条：媒体总数、缺失文件、无缩略图、待自动打标、回收站、磁盘占用与剩余空间。
import type { HealthOverview } from '../../../../api/types'
import { formatBytes } from '../../../../format'

export function HealthStats({ health }: { health: HealthOverview }) {
  return (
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
        <span className="data-stat__num data-stat__num--sm">
          {formatBytes(health.data_dir_bytes)}
        </span>
        <span className="data-stat__label">
          数据占用 · 数据库 {formatBytes(health.db_bytes)}（WAL {formatBytes(health.wal_bytes)}）·
          代理 {formatBytes(health.proxies_bytes)}
          {health.proxy_max_bytes > 0 ? ' / ' + formatBytes(health.proxy_max_bytes) : ''} · 回收站{' '}
          {formatBytes(health.trash_bytes)} · 备份 {formatBytes(health.backups_bytes)}
        </span>
      </div>
      <div className="data-stat">
        <span className="data-stat__num data-stat__num--sm">
          {formatBytes(health.disk_free_bytes)}
        </span>
        <span className="data-stat__label">磁盘剩余空间</span>
      </div>
      <p className="admin-hint data-version">
        版本 {health.version} · 构建 {health.git_sha}
        {health.build_epoch > 0 ? ` · ${new Date(health.build_epoch * 1000).toLocaleString()}` : ''}
      </p>
    </div>
  )
}
