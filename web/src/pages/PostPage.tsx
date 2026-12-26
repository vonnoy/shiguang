import { Play } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { postApi } from '../api/posts'
import type { MediaItem, PostDetail } from '../api/types'
import { AmbientBackdrop } from '../components/AmbientBackdrop'
import { BackButton } from '../components/IconButtons'
import { InteractionPanel } from '../components/InteractionPanel'
import { MediaErrorPanel, MediaLoader } from '../components/MediaState'
import { VideoPlayer } from '../components/VideoPlayer'
import { ViewImage } from '../components/ViewImage'
import { WatchTogether } from '../components/WatchTogether'
import { formatDateTime, formatTakenRange } from '../format'
import { useScrollRestoration } from '../hooks/useScrollRestoration'
import { useViewUrl } from '../hooks/useViewUrl'

function PostVideo({ item }: { item: MediaItem }) {
  const view = useViewUrl(item)
  if (view.failed) {
    return (
      <div
        className="post-media__video post-media__pending"
        style={item.thumb_url ? { backgroundImage: `url(${apiUrl(item.thumb_url)})` } : undefined}
      >
        <MediaErrorPanel
          icon="video"
          title="预览准备失败"
          description={view.error}
          onRetry={view.retry}
        />
      </div>
    )
  }
  if (!view.ready) {
    return (
      <div
        className="post-media__video post-media__pending"
        style={item.thumb_url ? { backgroundImage: `url(${apiUrl(item.thumb_url)})` } : undefined}
      >
        <MediaLoader
          label={
            typeof view.progress === 'number' ? `正在准备视频… ${view.progress}%` : '正在准备视频…'
          }
        />
      </div>
    )
  }
  return (
    <VideoPlayer
      className="post-media__video-wrap"
      videoClassName="post-media__video"
      src={view.url}
      poster={item.thumb_url ? apiUrl(item.thumb_url) : undefined}
      preload="metadata"
    />
  )
}

/**
 * 帖子详情（浏览者）：标题 + 正文 + 按帖子顺序播放的媒体。
 * - 图片：点图或点"在时间轴中查看"回到首页时间轴并定位高亮（/?focus=media:{id}）
 * - 视频：可以直接完整播放，下面的按钮同样能回时间轴
 */
export function PostPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [post, setPost] = useState<PostDetail | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [watching, setWatching] = useState(false)
  const scrollRef = useRef<HTMLDivElement>(null)
  useScrollRestoration(scrollRef, { ready: !!post })

  useEffect(() => {
    let cancelled = false
    setPost(null)
    setError(null)
    window.scrollTo?.(0, 0)
    postApi
      .detail(Number(id))
      .then((d) => {
        if (!cancelled) setPost(d)
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [id])

  const range = post ? formatTakenRange(post.taken_from, post.taken_to) : ''

  return (
    <div className="timeline">
      <AmbientBackdrop src={post?.media[0]?.thumb_url ? apiUrl(post.media[0].thumb_url) : null} />
      <header className="topbar">
        <BackButton onClick={() => navigate(-1)} />
        <div className="topbar__spacer" />
        {post && post.media.length > 0 && (
          <button type="button" className="chip chip--primary" onClick={() => setWatching(true)}>
            <Play size={15} fill="currentColor" strokeWidth={0} /> 一起看
          </button>
        )}
      </header>

      <div className="timeline__scroll" ref={scrollRef}>
        {error && <div className="state state--error">加载失败：{error}</div>}
        {!post && !error && <div className="state">加载中…</div>}
        {post && (
          <article className="post-article glass">
            <header className="post-article__head">
              {post.featured && <span className="post-article__badge">精选</span>}
              <h1 className="post-article__title">{post.title}</h1>
              <div className="post-article__meta">
                <span>{formatDateTime(post.published_at)} 发布</span>
                {range && <span>{range}</span>}
                <span>{post.media.length} 张</span>
              </div>
            </header>

            {post.body && <div className="post-article__body">{post.body}</div>}

            <div className="post-article__media">
              {post.media.map((m, index) => (
                <figure className="post-media" key={m.id}>
                  {m.kind === 'video' ? (
                    <PostVideo item={m} />
                  ) : (
                    <button
                      type="button"
                      className="post-media__photo"
                      onClick={() => navigate(`/media/${m.id}`)}
                      title="点击查看大图（可放大）"
                    >
                      <ViewImage item={m} loading="lazy" draggable={false} />
                    </button>
                  )}
                  <figcaption className="post-media__caption">
                    <span className="post-media__no">{index + 1}</span>
                    <span className="post-media__time">{formatDateTime(m.taken_at)}</span>
                    <Link className="post-media__jump" to={`/?focus=media:${m.id}`}>
                      在时间轴中查看 →
                    </Link>
                  </figcaption>
                </figure>
              ))}
            </div>

            <div className="post-article__social">
              <InteractionPanel targetType="post" targetId={post.id} />
            </div>
          </article>
        )}
      </div>

      {watching && post && (
        <WatchTogether
          title={post.title || '一起看'}
          items={post.media}
          onClose={() => setWatching(false)}
        />
      )}
    </div>
  )
}
