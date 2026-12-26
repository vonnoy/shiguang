import { Play } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { collectionApi } from '../api/collections'
import type { CollectionDetail, MediaItem } from '../api/types'
import { AmbientBackdrop } from '../components/AmbientBackdrop'
import { useHide } from '../components/HideProvider'
import { BackButton } from '../components/IconButtons'
import { MediaCard } from '../components/MediaCard'
import { WatchTogether } from '../components/WatchTogether'
import { useInfiniteMedia } from '../hooks/useInfiniteMedia'
import { useScrollRestoration } from '../hooks/useScrollRestoration'

/**
 * 浏览者看到的"合集"小专题页：
 * 封面 + 名称 + 一句简介 → 置顶的 0~3 张（"精选"）→ 完整时间轴（游标分页，滚到底自动加载）。
 * 页面里只出现合集名（如"客厅""小猫"），不出现标签/维度这些整理概念。
 */
export function CollectionPage() {
  const params = useParams()
  const dimension = params.dimension ?? ''
  const value = params.value ?? ''
  const navigate = useNavigate()

  const [detail, setDetail] = useState<CollectionDetail | null>(null)
  const [detailError, setDetailError] = useState<string | null>(null)
  const [watchItems, setWatchItems] = useState<MediaItem[] | null>(null)
  const [watchLoading, setWatchLoading] = useState(false)
  const { hiddenIds, tick: hideTick } = useHide()

  const loadPage = useCallback(
    (
      params: { cursor?: string | null; limit?: number; direction: 'desc' | 'asc' },
      signal?: AbortSignal,
    ) => collectionApi.media(dimension, value, params, signal),
    [dimension, value],
  )
  const {
    items,
    initialLoading,
    loadingMore,
    error: listError,
    hasMore,
    loadMore,
    reload,
  } = useInfiniteMedia('desc', loadPage)

  // 隐藏了某张之后刷新详情和列表
  useEffect(() => {
    if (hideTick > 0) {
      reload()
      setDetail(null)
      setDetailError(null)
      collectionApi
        .detail(dimension, value)
        .then(setDetail)
        .catch((e: unknown) => setDetailError(e instanceof Error ? e.message : String(e)))
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hideTick])

  useEffect(() => {
    let cancelled = false
    setDetail(null)
    setDetailError(null)
    collectionApi
      .detail(dimension, value)
      .then((d) => {
        if (!cancelled) setDetail(d)
      })
      .catch((e: unknown) => {
        if (!cancelled) setDetailError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [dimension, value])

  // 滚动到底部附近时自动加载下一页
  const scrollRef = useRef<HTMLDivElement>(null)
  const sentinelRef = useRef<HTMLDivElement>(null)
  useScrollRestoration(scrollRef, {
    ready: !!detail && !initialLoading,
    hasMore,
    loadingMore,
    loadMore,
  })
  useEffect(() => {
    const sentinel = sentinelRef.current
    const root = scrollRef.current
    if (!sentinel || !root || !hasMore) return
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) loadMore()
      },
      { root, rootMargin: '600px 0px' },
    )
    io.observe(sentinel)
    return () => io.disconnect()
  }, [hasMore, loadMore])

  return (
    <div className="timeline">
      <AmbientBackdrop src={detail?.cover?.thumb_url ? apiUrl(detail.cover.thumb_url) : null} />
      <header className="topbar">
        <BackButton onClick={() => navigate(-1)} />
        <div className="topbar__spacer" />
        {detail && detail.total > 0 && (
          <button
            type="button"
            className="chip chip--primary"
            disabled={watchLoading}
            onClick={() => {
              void (async () => {
                // 一起看需要完整列表：把合集媒体翻页取全（最多 300 张）
                setWatchLoading(true)
                try {
                  const all: MediaItem[] = []
                  let cursor: string | null = null
                  for (let page = 0; page < 5; page++) {
                    const res = await collectionApi.media(dimension, value, {
                      limit: 60,
                      direction: 'desc',
                      cursor,
                    })
                    all.push(...res.items)
                    cursor = res.next_cursor
                    if (!cursor || all.length >= 300) break
                  }
                  setWatchItems(all.filter((m) => !hiddenIds.has(m.id)))
                } catch {
                  setWatchItems(items.filter((m) => !hiddenIds.has(m.id)))
                } finally {
                  setWatchLoading(false)
                }
              })()
            }}
          >
            {watchLoading ? (
              '准备中…'
            ) : (
              <>
                <Play size={15} fill="currentColor" strokeWidth={0} /> 一起看
              </>
            )}
          </button>
        )}
      </header>

      <div className="timeline__scroll" ref={scrollRef}>
        {detailError && !detail ? (
          <div className="state state--error">加载失败：{detailError}</div>
        ) : !detail ? (
          <div className="state">加载中…</div>
        ) : (
          <>
            <section className="collection-hero">
              {detail.cover?.thumb_url ? (
                <img
                  className="collection-hero__cover"
                  src={apiUrl(detail.cover.thumb_url)}
                  alt=""
                />
              ) : (
                <div className="collection-hero__cover collection-hero__cover--empty">合集</div>
              )}
              <div className="collection-hero__info">
                <h1 className="collection-hero__title">{detail.value}</h1>
                {detail.description && (
                  <p className="collection-hero__desc">{detail.description}</p>
                )}
                <div className="collection-hero__meta">共 {detail.total} 张</div>
              </div>
            </section>

            {detail.pinned.length > 0 && (
              <section className="collection-pinned" aria-label="精选">
                <div className="home-section__head">
                  <h2 className="home-section__title">精选</h2>
                  <span className="home-section__sub">置顶 {detail.pinned.length} 张</span>
                </div>
                <div className="pinned-row">
                  {detail.pinned.map((item) => (
                    <div className="pinned-row__item" key={item.id}>
                      <MediaCard item={item} />
                    </div>
                  ))}
                </div>
              </section>
            )}

            <section aria-label="全部">
              <div className="home-section__head collection-all__head">
                <h2 className="home-section__title">全部</h2>
                <span className="home-section__sub">{detail.total} 张</span>
              </div>
              {initialLoading ? (
                <div className="state">加载中…</div>
              ) : listError && items.length === 0 ? (
                <div className="state state--error">加载失败：{listError}</div>
              ) : items.length === 0 ? (
                <div className="state">这个合集里还没有照片</div>
              ) : (
                <div className="collection-grid">
                  {items.map((item) => (
                    <MediaCard key={item.id} item={item} />
                  ))}
                </div>
              )}
            </section>

            {hasMore && (
              <div ref={sentinelRef} className="state state--small">
                加载更多…
              </div>
            )}
            {loadingMore && <div className="state state--small">加载中…</div>}
            {listError && items.length > 0 && (
              <div className="state state--small state--error">加载失败：{listError}</div>
            )}
            {!hasMore && items.length > 0 && <div className="state state--small">已经到底啦</div>}
          </>
        )}
      </div>

      {watchItems && (
        <WatchTogether
          title={detail?.value ?? '一起看'}
          items={watchItems}
          onClose={() => setWatchItems(null)}
        />
      )}
    </div>
  )
}
