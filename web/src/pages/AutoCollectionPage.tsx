import { Play } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { collectionApi } from '../api/collections'
import type { AutoCollectionDetail } from '../api/types'
import { AmbientBackdrop } from '../components/AmbientBackdrop'
import { useHide } from '../components/HideProvider'
import { BackButton } from '../components/IconButtons'
import { MediaCard } from '../components/MediaCard'
import { WatchTogether } from '../components/WatchTogether'
import { useScrollRestoration } from '../hooks/useScrollRestoration'

/**
 * 自动合集页：封面 + 名称 + 一句自动生成的说明 + 全部媒体网格。
 * 对浏览者来说和普通合集页长得一样，只是多一个"自动整理"的小标记。
 */
export function AutoCollectionPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const { hiddenIds, tick } = useHide()
  const [detail, setDetail] = useState<AutoCollectionDetail | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [watching, setWatching] = useState(false)
  const scrollRef = useRef<HTMLDivElement>(null)
  useScrollRestoration(scrollRef, { ready: !!detail })

  useEffect(() => {
    let cancelled = false
    setError(null)
    collectionApi
      .autoDetail(Number(id))
      .then((d) => {
        if (!cancelled) setDetail(d)
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [id, tick])

  const items = (detail?.items ?? []).filter((m) => !hiddenIds.has(m.id))

  return (
    <div className="timeline">
      <AmbientBackdrop src={detail?.cover?.thumb_url ? apiUrl(detail.cover.thumb_url) : null} />
      <header className="topbar">
        <BackButton onClick={() => navigate(-1)} />
        <div className="topbar__spacer" />
        {items.length > 0 && (
          <button type="button" className="chip chip--primary" onClick={() => setWatching(true)}>
            <Play size={15} fill="currentColor" strokeWidth={0} /> 一起看
          </button>
        )}
      </header>

      <div className="timeline__scroll" ref={scrollRef}>
        {error && !detail ? (
          <div className="state state--error">加载失败：{error}</div>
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
                <div className="auto-badge-row">
                  <span className="auto-badge">自动整理</span>
                  {detail.pinned && <span className="auto-badge auto-badge--pinned">已固定</span>}
                </div>
                <h1 className="collection-hero__title">{detail.label}</h1>
                {detail.description && (
                  <p className="collection-hero__desc">{detail.description}</p>
                )}
                <div className="collection-hero__meta">共 {items.length} 张</div>
              </div>
            </section>

            {items.length === 0 ? (
              <div className="state">这个合集里暂时没有可以看的照片了</div>
            ) : (
              <div className="collection-grid">
                {items.map((item) => (
                  <MediaCard key={item.id} item={item} />
                ))}
              </div>
            )}
          </>
        )}
      </div>

      {watching && (
        <WatchTogether
          title={detail?.label ?? '一起看'}
          items={items}
          onClose={() => setWatching(false)}
        />
      )}
    </div>
  )
}
