import { Play, Quote, RefreshCw } from 'lucide-react'
import { memo, useCallback, useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { apiUrl } from '../api/client'
import type { HomeOverview, MediaItem } from '../api/types'
import { formatMonthDay } from '../format'
import { MediaCard } from './MediaCard'
import { WatchTogether } from './WatchTogether'

const DISMISS_KEY = 'shiguang.ingest.dismissed'

/** 横幅的"身份"：日期 + 数量 + 来源。数量变了说明又有新东西进来，之前关掉的横幅要重新出现。 */
function bannerKey(overview: HomeOverview): string {
  const src = overview.ingest.sources.map((s) => `${s.name}:${s.count}`).join('|')
  return `${overview.today_date}:${overview.ingest.count}:${src}`
}

/** 主视觉用的图片：照片优先用浏览器可直接显示的原图（更清晰），视频用缩略图，失败则回退缩略图 */
function heroImage(item: MediaItem | undefined): string | null {
  if (!item) return null
  if (item.kind === 'photo' && item.view_state === 'ready') return apiUrl(item.view_url)
  return item.thumb_url ? apiUrl(item.thumb_url) : null
}

/**
 * 首页顶部区块（Apple TV 式内容架）：
 * 1. 新入库横幅（细提示条，可关掉）
 * 2. 主视觉 Hero：今天/最近的主图 + 「一起看」「查看这张」
 * 3. 今天的更多照片（横向内容架）
 * 4. 合集 / 自动整理（16:10 海报卡片内容架，标题压在封面上）
 * 5. 那年今日（按年份横向内容架）
 * 6. "全部回忆" 大标题，下面接时间轴
 */
const FALLBACK_QUOTES: { text: string; from?: string }[] = [
  { text: '生活明朗，万物可爱，人间值得，未来可期。' },
  { text: '把平凡的日子，慢慢过成一首温柔的小诗。' },
  { text: '风起于青萍之末，浪成于微澜之间。', from: '《风赋》' },
  { text: '愿你眼里有光，心中有暖，身边有爱。' },
  { text: '那些看似不起波澜的日复一日，终会在某天让你看到坚持的意义。' },
  { text: '去吹吹风吧，能清醒的话，感冒也没关系。', from: '网络' },
  { text: '山有顶峰，湖有彼岸，万物皆有回转。', from: '《人民日报》' },
  { text: '日子常新，未来不远，平凡的日子也会泛着光。' },
  { text: 'And so gently the days go by, like light through leaves.', from: 'Unknown' },
  { text: 'Collect moments, not things; the light will remember for us.', from: 'Unknown' },
  { text: 'Every ordinary day is a page worth keeping.', from: 'Unknown' },
  { text: 'Somewhere, something incredible is waiting to be known.', from: 'Carl Sagan' },
  { text: 'We are all stardust, learning to remember the light.', from: 'Unknown' },
]

interface DailyQuote {
  text: string
  from?: string
}

async function fetchChineseQuote(signal: AbortSignal): Promise<DailyQuote | null> {
  try {
    const res = await fetch('https://v1.hitokoto.cn/?c=d&c=e&c=i&c=j&c=f&encode=json', {
      signal,
      cache: 'no-store',
    })
    if (!res.ok) return null
    const data = (await res.json()) as { hitokoto?: unknown; from?: unknown; from_who?: unknown }
    if (typeof data.hitokoto !== 'string' || !data.hitokoto.trim()) return null
    const fromWho =
      typeof data.from_who === 'string' && data.from_who.trim() ? data.from_who.trim() : ''
    const from = typeof data.from === 'string' && data.from.trim() ? data.from.trim() : ''
    const source = fromWho && from && fromWho !== from ? `${fromWho} / ${from}` : fromWho || from
    return { text: data.hitokoto.trim(), from: source || undefined }
  } catch {
    return null
  }
}

async function fetchEnglishQuote(signal: AbortSignal): Promise<DailyQuote | null> {
  try {
    const res = await fetch('https://dummyjson.com/quotes/random', { signal, cache: 'no-store' })
    if (!res.ok) return null
    const data = (await res.json()) as { quote?: unknown; author?: unknown }
    if (typeof data.quote !== 'string' || !data.quote.trim()) return null
    const author = typeof data.author === 'string' && data.author.trim() ? data.author.trim() : ''
    return { text: data.quote.trim(), from: author || undefined }
  } catch {
    return null
  }
}

async function fetchDailyQuote(signal: AbortSignal): Promise<DailyQuote | null> {
  // 中英文随机：中文来自一言（文学/原创/诗词/网易云/网络），英文来自 DummyJSON 语录
  if (Math.random() < 0.5) {
    return (await fetchChineseQuote(signal)) ?? (await fetchEnglishQuote(signal))
  }
  return (await fetchEnglishQuote(signal)) ?? (await fetchChineseQuote(signal))
}

export const HomeSections = memo(function HomeSections({
  overview,
}: {
  overview: HomeOverview | null
}) {
  const [dailyQuote, setDailyQuote] = useState<DailyQuote>(
    () => FALLBACK_QUOTES[Math.floor(Math.random() * FALLBACK_QUOTES.length)],
  )
  const [quoteLoading, setQuoteLoading] = useState(false)

  const loadQuote = useCallback(() => {
    const controller = new AbortController()
    const timer = window.setTimeout(() => controller.abort(), 4500)
    setQuoteLoading(true)
    fetchDailyQuote(controller.signal)
      .then((q) => {
        if (q) setDailyQuote(q)
        else setDailyQuote(FALLBACK_QUOTES[Math.floor(Math.random() * FALLBACK_QUOTES.length)])
      })
      .finally(() => {
        window.clearTimeout(timer)
        setQuoteLoading(false)
      })
    return () => {
      window.clearTimeout(timer)
      controller.abort()
    }
  }, [])

  useEffect(() => {
    const cancel = loadQuote()
    return cancel
  }, [loadQuote])
  const [dismissedKey, setDismissedKey] = useState<string>(() => {
    try {
      return window.localStorage.getItem(DISMISS_KEY) ?? ''
    } catch {
      return ''
    }
  })
  const [watchOpen, setWatchOpen] = useState(false)

  if (!overview) return null

  const key = bannerKey(overview)
  const showBanner = overview.ingest.count > 0 && dismissedKey !== key
  const sourcesText = overview.ingest.sources.map((s) => s.name).join('、')
  const todayAll = overview.today.items
  const lead = todayAll[0]
  const restToday = todayAll.slice(1)
  const hasToday = todayAll.length > 0
  const todayLabel = overview.today.mode === 'today' ? '今天' : '最近'
  const hasOnThisDay = overview.on_this_day.length > 0
  const collections = overview.collections ?? []
  const autoCollections = overview.auto_collections ?? []
  const hasCollections = collections.length > 0 || autoCollections.length > 0

  if (!showBanner && !hasToday && !hasOnThisDay && !hasCollections) return null

  const dismissBanner = () => {
    try {
      window.localStorage.setItem(DISMISS_KEY, key)
    } catch {
      // 隐私模式下 localStorage 可能不可用，忽略即可
    }
    setDismissedKey(key)
  }

  const heroBg = heroImage(lead)

  return (
    <div className="home-sections">
      <header className="page-large-title">
        <h1>回忆</h1>
        <button
          type="button"
          className={`home-quote ${quoteLoading ? 'is-loading' : ''}`}
          onClick={() => loadQuote()}
          title="点击换一句"
          aria-label="换一句语录"
        >
          <Quote size={15} strokeWidth={1.8} aria-hidden="true" />
          <span className="home-quote__text">
            {dailyQuote.text}
            {dailyQuote.from && <span className="home-quote__from">—— {dailyQuote.from}</span>}
          </span>
          <RefreshCw
            size={13}
            strokeWidth={1.8}
            className="home-quote__refresh"
            aria-hidden="true"
          />
        </button>
      </header>
      {showBanner && (
        <div className="ingest-banner" role="status">
          <span className="ingest-banner__dot" aria-hidden="true" />
          <span className="ingest-banner__text">
            今天新增 {overview.ingest.count} 张{sourcesText ? `，来自 ${sourcesText}` : ''}
          </span>
          <button
            type="button"
            className="ingest-banner__close"
            onClick={dismissBanner}
            aria-label="关闭横幅"
          >
            ×
          </button>
        </div>
      )}

      {hasToday && lead && (
        <section className="tv-hero" aria-label={todayLabel}>
          {heroBg && (
            <div
              className="tv-hero__bg"
              style={{ backgroundImage: `url(${heroBg})` }}
              aria-hidden="true"
            />
          )}
          <div className="tv-hero__scrim" aria-hidden="true" />
          {lead.kind === 'video' && (
            <span className="tv-hero__badge" aria-hidden="true">
              <svg viewBox="0 0 24 24" width="12" height="12">
                <path fill="currentColor" d="M8 5v14l11-7z" />
              </svg>
              视频
            </span>
          )}
          <div className="tv-hero__content">
            <div className="tv-hero__kicker">
              {todayLabel}
              {overview.today.date ? ` · ${formatMonthDay(overview.today.date)}` : ''}
            </div>
            <h1 className="tv-hero__title">{todayLabel}</h1>
            <div className="tv-hero__meta">{todayAll.length} 张照片和视频</div>
            <div className="tv-hero__actions">
              <button
                type="button"
                className="btn btn--primary tv-hero__play"
                onClick={() => setWatchOpen(true)}
              >
                <Play size={16} fill="currentColor" strokeWidth={0} />
                一起看
              </button>
              <Link className="tv-hero__ghost" to={`/media/${lead.id}`}>
                查看这张
              </Link>
            </div>
          </div>
        </section>
      )}

      {restToday.length > 0 && (
        <section className="home-section shelf-section" aria-label={`${todayLabel}更多`}>
          <div className="home-section__head">
            <h2 className="home-section__title">{todayLabel}更多</h2>
            <span className="home-section__sub">{restToday.length} 张</span>
          </div>
          <div className="shelf">
            {restToday.map((item) => (
              <div className="shelf-item shelf-item--landscape" key={item.id}>
                <MediaCard item={item} hideSelect />
              </div>
            ))}
          </div>
        </section>
      )}

      {collections.length > 0 && (
        <section className="home-section shelf-section" aria-label="合集">
          <div className="home-section__head">
            <h2 className="home-section__title">合集</h2>
            <span className="home-section__sub">{collections.length} 个</span>
          </div>
          <div className="shelf">
            {collections.map((c) => (
              <Link
                key={`${c.dimension}:${c.value}`}
                className="collection-card"
                to={`/collections/${encodeURIComponent(c.dimension)}/${encodeURIComponent(c.value)}`}
              >
                <div className="collection-card__cover">
                  {c.cover?.thumb_url ? (
                    <img src={apiUrl(c.cover.thumb_url)} alt="" loading="lazy" draggable={false} />
                  ) : (
                    <div className="media-card__placeholder">合集</div>
                  )}
                </div>
                <div className="collection-card__caption">
                  <div className="collection-card__row">
                    <span className="collection-card__name">{c.value}</span>
                    <span className="collection-card__count">{c.count} 张</span>
                  </div>
                  {c.description && <div className="collection-card__desc">{c.description}</div>}
                </div>
              </Link>
            ))}
          </div>
        </section>
      )}

      {autoCollections.length > 0 && (
        <section className="home-section shelf-section" aria-label="自动整理">
          <div className="home-section__head">
            <h2 className="home-section__title">自动整理</h2>
            <span className="home-section__sub">{autoCollections.length} 个</span>
          </div>
          <div className="shelf">
            {autoCollections.map((a) => (
              <Link
                key={a.id}
                className="collection-card collection-card--auto"
                to={`/auto-collections/${a.id}`}
              >
                <div className="collection-card__cover">
                  {a.cover?.thumb_url ? (
                    <img src={apiUrl(a.cover.thumb_url)} alt="" loading="lazy" draggable={false} />
                  ) : (
                    <div className="media-card__placeholder">合集</div>
                  )}
                  <span className="auto-tag">{a.pinned ? '已固定' : '自动'}</span>
                </div>
                <div className="collection-card__caption">
                  <div className="collection-card__row">
                    <span className="collection-card__name">{a.label}</span>
                    <span className="collection-card__count">{a.count} 张</span>
                  </div>
                  {a.description && <div className="collection-card__desc">{a.description}</div>}
                </div>
              </Link>
            ))}
          </div>
        </section>
      )}

      {hasOnThisDay && (
        <section className="home-section on-this-day shelf-section" aria-label="那年今日">
          <div className="home-section__head">
            <span className="seal" aria-hidden="true">
              昔
            </span>
            <h2 className="home-section__title">那年今日</h2>
            <span className="home-section__sub">{formatMonthDay(overview.today_date)}</span>
          </div>
          {overview.on_this_day.map((group) => (
            <div className="otd-group" key={group.year}>
              <div className="otd-group__label">
                {group.year} 年
                {group.total > group.items.length + group.posts.length && (
                  <span className="otd-group__more"> · 共 {group.total} 条</span>
                )}
              </div>
              {group.posts.length > 0 && (
                <div className="otd-posts">
                  {group.posts.map((post) => (
                    <Link key={post.id} to={`/posts/${post.id}`} className="otd-post">
                      {post.cover?.thumb_url ? (
                        <img src={apiUrl(post.cover.thumb_url)} alt="" loading="lazy" />
                      ) : null}
                      <div className="otd-post__text">
                        <div className="otd-post__title">{post.title || '未命名帖子'}</div>
                        <div className="otd-post__excerpt">
                          {post.excerpt || `共 ${post.media_count} 张照片`}
                        </div>
                      </div>
                      {post.featured && <span className="otd-post__star">精选</span>}
                    </Link>
                  ))}
                </div>
              )}
              <div className="otd-items">
                {group.items.map((item) => (
                  <div className="otd-item" key={item.id}>
                    <MediaCard item={item} />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </section>
      )}

      <div className="home-sections__divider">
        <span>全部回忆</span>
      </div>

      {watchOpen && hasToday && (
        <WatchTogether title={todayLabel} items={todayAll} onClose={() => setWatchOpen(false)} />
      )}
    </div>
  )
})
