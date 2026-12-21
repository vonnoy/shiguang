import { memo } from 'react'
import { Link } from 'react-router-dom'
import { apiUrl } from '../api/client'
import type { PostCard } from '../api/types'
import { formatTakenRange } from '../format'

/**
 * 混合流里的帖子卡片：占两列宽的大卡片（横向：左封面、右文字面板）。
 * 封面 + 文楷标题 + 正文摘要 + "拍摄于 X 年 X 月" + 张数角标；精选帖左上角有"精选"标。
 */
export const PostTile = memo(function PostTile({ post }: { post: PostCard }) {
  const cover = post.cover?.thumb_url ? apiUrl(post.cover.thumb_url) : null
  const range = formatTakenRange(post.taken_from, post.taken_to)
  return (
    <Link
      to={`/posts/${post.id}`}
      className="post-tile"
      aria-label={`帖子：${post.title}`}
      data-post-id={post.id}
    >
      <div className="post-tile__cover">
        {cover ? (
          <img src={cover} alt="" loading="lazy" decoding="async" draggable={false} />
        ) : (
          <div className="media-card__placeholder">还没有封面</div>
        )}
        {post.featured && <span className="post-tile__star">精选</span>}
        <span className="post-tile__count">{post.media_count} 张</span>
      </div>
      <div className="post-tile__body">
        <h3 className="post-tile__title">{post.title || '未命名帖子'}</h3>
        {post.excerpt && <p className="post-tile__excerpt">{post.excerpt}</p>}
        <div className="post-tile__meta">
          {range}
          {range && post.media_count > 0 ? ' · ' : ''}
          {post.media_count > 0 ? `${post.media_count} 张照片` : ''}
        </div>
      </div>
    </Link>
  )
})
