import type { ReactNode } from 'react'
import { apiUrl } from '../../api/client'
import { formatDuration } from '../../components/MediaCard'

export interface QueueThumbItem {
  id: number
  thumb_url: string | null
  kind: string
  duration_ms: number | null
}

interface QueueItemCardProps {
  item: QueueThumbItem
  selected: boolean
  /** 选中角标内容（时间轴里是选择顺序数字，待整理队列里是 ✓） */
  checkLabel: string
  onToggle: () => void
  /** 是否显示「已经出现在某篇帖子里」标记 */
  inPost?: boolean
  /** 卡片下方附加内容（待整理队列用来显示标签列表） */
  children?: ReactNode
}

/** 后台圈图网格里的单张媒体卡片（待整理队列 / 时间轴整理共用）。 */
export function QueueItemCard({
  item,
  selected,
  checkLabel,
  onToggle,
  inPost = false,
  children,
}: QueueItemCardProps) {
  return (
    <div className={`queue-item ${selected ? 'is-selected' : ''}`}>
      <button
        type="button"
        className="queue-item__thumb"
        onClick={onToggle}
        aria-pressed={selected}
      >
        {item.thumb_url ? (
          <img src={apiUrl(item.thumb_url)} alt="" loading="lazy" />
        ) : (
          <div className="media-card__placeholder">无缩略图</div>
        )}
        <span className="queue-item__check">{checkLabel}</span>
        {inPost && (
          <span className="queue-item__flag" title="已经出现在某篇帖子里">
            帖
          </span>
        )}
        {item.kind === 'video' && (
          <span className="media-card__badge">{formatDuration(item.duration_ms)}</span>
        )}
      </button>
      {children}
    </div>
  )
}
