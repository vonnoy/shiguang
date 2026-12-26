import { Download, Maximize2, MessageCircle, Minimize2, Play, Radio } from 'lucide-react'
import { Link } from 'react-router-dom'
import { apiUrl } from '../../api/client'
import type { MediaDetail } from '../../api/types'
import { formatDateTime } from '../../format'

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`
}

interface MobileBarProps {
  detail: MediaDetail
  onOpenSocial: () => void
  zoom: number
  onToggleZoom: () => void
  showLive: boolean
  onToggleLive: () => void
  photoReady: boolean
  immersive: boolean
}

/** 手机端底部悬浮操作条：下载原图 / 互动 / 放大|还原 / 实况，等宽排列不遮挡画面。 */
export function MobileActionBar({
  detail,
  onOpenSocial,
  zoom,
  onToggleZoom,
  showLive,
  onToggleLive,
  photoReady,
  immersive,
}: MobileBarProps) {
  const kindLabel = detail.kind === 'video' ? '原视频' : '原图'
  return (
    <div
      className={`viewer__mobile-bar glass ${immersive ? 'is-hidden' : ''}`}
      role="toolbar"
      aria-label="媒体操作"
    >
      <a
        className="viewer__mobile-action"
        href={apiUrl(detail.file_url)}
        download={detail.path.split('/').pop() || undefined}
        title={`下载${kindLabel}（未压缩）`}
      >
        <Download size={19} strokeWidth={1.9} />
        <span>下载{kindLabel}</span>
      </a>
      <button type="button" className="viewer__mobile-action" onClick={onOpenSocial}>
        <MessageCircle size={19} strokeWidth={1.8} />
        <span>互动</span>
      </button>
      {detail.kind === 'photo' && photoReady && (
        <button
          type="button"
          className={`viewer__mobile-action ${zoom > 1 ? 'is-active' : ''}`}
          onClick={onToggleZoom}
        >
          {zoom > 1 ? (
            <Minimize2 size={19} strokeWidth={1.9} />
          ) : (
            <Maximize2 size={19} strokeWidth={1.9} />
          )}
          <span>{zoom > 1 ? '还原' : '放大'}</span>
        </button>
      )}
      {detail.live_video && (
        <button
          type="button"
          className={`viewer__mobile-action ${showLive ? 'is-active' : ''}`}
          onClick={onToggleLive}
        >
          {showLive ? (
            <Radio size={19} strokeWidth={1.9} />
          ) : (
            <Play size={18} fill="currentColor" strokeWidth={0} />
          )}
          <span>{showLive ? '照片' : '实况'}</span>
        </button>
      )}
    </div>
  )
}

/** 详情侧栏“信息”页：拍摄信息、文件信息与下载入口。 */
export function ViewerInfoPanel({ detail }: { detail: MediaDetail }) {
  const kindLabel = detail.kind === 'video' ? '原视频' : '原图'
  const rows: { label: string; value: string }[] = [
    { label: '拍摄时间', value: formatDateTime(detail.taken_at) },
    {
      label: '尺寸',
      value: detail.width && detail.height ? `${detail.width} × ${detail.height}` : '未知',
    },
    { label: '文件大小', value: formatBytes(detail.file_size) },
    { label: '类型', value: detail.kind === 'video' ? '视频' : '照片' },
    {
      label: '时间来源',
      value:
        detail.taken_at_source === 'exif'
          ? 'EXIF'
          : detail.taken_at_source === 'video_meta'
            ? '视频元数据'
            : '文件修改时间（无拍摄时间信息）',
    },
    { label: '相对路径', value: detail.path },
  ]
  return (
    <div className="viewer-info">
      <dl className="viewer-info__list">
        {rows.map((r) => (
          <div key={r.label} className="viewer-info__row">
            <dt>{r.label}</dt>
            <dd>{r.value}</dd>
          </div>
        ))}
      </dl>
      <a
        className="btn btn--primary viewer-info__download"
        href={apiUrl(detail.file_url)}
        download={detail.path.split('/').pop() || undefined}
      >
        <Download size={16} strokeWidth={2} />
        下载{kindLabel}（未压缩）
      </a>
      {detail.posts.length > 0 && (
        <div className="viewer-info__posts">
          <div className="viewer-info__section-title">出现在帖子</div>
          <div className="viewer-info__post-list">
            {detail.posts.map((p) => (
              <Link key={p.id} to={`/posts/${p.id}`} className="chip chip--small">
                {p.title || '未命名帖子'}
              </Link>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
