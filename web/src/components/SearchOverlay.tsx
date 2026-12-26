import { ChevronRight, FileText, History, Image as ImageIcon, Search, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Link } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { discoverApi } from '../api/discover'
import type { SearchResponse } from '../api/types'
import { CloseButton } from './IconButtons'
import { useDialogFocus } from './ui/useDialogFocus'

const RECENT_KEY = 'shiguang.recent_searches'

function loadRecent(): string[] {
  try {
    const raw = localStorage.getItem(RECENT_KEY)
    if (!raw) return []
    const arr = JSON.parse(raw)
    return Array.isArray(arr) ? arr.filter((x) => typeof x === 'string').slice(0, 5) : []
  } catch {
    return []
  }
}

function saveRecent(q: string): string[] {
  const next = [q, ...loadRecent().filter((x) => x !== q)].slice(0, 5)
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next))
  } catch {
    // ignore
  }
  return next
}

/**
 * 浏览者搜索浮层。
 * 按「合集 / 自动整理 / 帖子」分组展示结果（不出现"标签/维度"等整理概念）；
 * 250ms 防抖；最近 5 次搜索存在 localStorage。
 */
export function SearchOverlay({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [q, setQ] = useState('')
  const [result, setResult] = useState<SearchResponse | null>(null)
  const [loading, setLoading] = useState(false)
  const [recent, setRecent] = useState<string[]>(() => loadRecent())
  const inputRef = useRef<HTMLInputElement>(null)
  const panelRef = useDialogFocus<HTMLDivElement>(open)

  useEffect(() => {
    if (!open) return
    setResult(null)
    setQ('')
    setRecent(loadRecent())
    const t = window.setTimeout(() => inputRef.current?.focus(), 60)
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => {
      window.clearTimeout(t)
      window.removeEventListener('keydown', onKey)
    }
  }, [open, onClose])

  useEffect(() => {
    if (!open) return
    const query = q.trim()
    if (!query) {
      setResult(null)
      setLoading(false)
      return
    }
    setLoading(true)
    let cancelled = false
    const timer = window.setTimeout(async () => {
      try {
        const data = await discoverApi.search(query)
        if (!cancelled) setResult(data)
      } catch {
        if (!cancelled) setResult({ collections: [], auto_collections: [], posts: [] })
      } finally {
        if (!cancelled) setLoading(false)
      }
    }, 250)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [q, open])

  if (!open) return null

  const commit = (term: string) => {
    const t = term.trim()
    if (!t) return
    setRecent(saveRecent(t))
    setQ(t)
  }

  const empty =
    result !== null &&
    !loading &&
    result.collections.length === 0 &&
    result.auto_collections.length === 0 &&
    result.posts.length === 0

  const resultCount = result
    ? result.collections.length + result.auto_collections.length + result.posts.length
    : 0

  // 用 Portal 挂到 body：.timeline 有自己的堆叠上下文（z-index: 1），
  // 留在里面打开全屏搜索时会被手机底部 Tab 栏（z-index: 80）盖住。
  return createPortal(
    <div className="search-mask" onClick={onClose}>
      <div
        ref={panelRef}
        tabIndex={-1}
        className="search-panel"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="搜索"
      >
        <div className="search-panel__bar">
          <span className="search-panel__icon" aria-hidden="true">
            <Search size={20} strokeWidth={1.9} />
          </span>
          <input
            ref={inputRef}
            className="search-panel__input"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') commit(q)
            }}
            placeholder="搜索合集、整理和帖子…"
            maxLength={100}
            aria-label="搜索关键词"
          />
          {q && (
            <button
              type="button"
              className="search-panel__clear"
              onClick={() => {
                setQ('')
                inputRef.current?.focus()
              }}
              aria-label="清空搜索"
            >
              <X size={14} strokeWidth={2.2} />
            </button>
          )}
          <kbd className="search-panel__esc">Esc</kbd>
          <CloseButton onClick={onClose} label="关闭搜索" className="search-panel__close" />
        </div>

        <div className="search-panel__body">
          {!q.trim() ? (
            recent.length > 0 ? (
              <div className="search-recent">
                <div className="search-group__title">
                  <History size={13} strokeWidth={1.9} aria-hidden="true" />
                  最近搜索
                </div>
                <div className="search-recent__chips">
                  {recent.map((r) => (
                    <button key={r} type="button" className="search-chip" onClick={() => setQ(r)}>
                      {r}
                    </button>
                  ))}
                </div>
              </div>
            ) : (
              <div className="search-hint">
                <span className="search-hint__icon" aria-hidden="true">
                  <Search size={22} strokeWidth={1.6} />
                </span>
                <div className="search-hint__title">搜索回忆</div>
                <div className="search-hint__desc">输入关键词查找合集、自动整理和帖子</div>
                <div className="search-hint__examples">
                  <span>试试</span>
                  {['小猫', '客厅', '旅行'].map((w) => (
                    <button key={w} type="button" className="search-chip" onClick={() => setQ(w)}>
                      {w}
                    </button>
                  ))}
                </div>
              </div>
            )
          ) : loading && !result ? (
            <div className="search-state">
              <span className="search-state__spinner" aria-hidden="true" />
              搜索中…
            </div>
          ) : empty ? (
            <div className="search-state">
              <span className="search-state__icon" aria-hidden="true">
                <Search size={18} strokeWidth={1.6} />
              </span>
              没找到相关的内容，换个词试试
            </div>
          ) : result ? (
            <>
              <div className="search-summary">
                找到 {resultCount} 项与「{q.trim()}」相关的内容
              </div>
              {result.collections.length > 0 && (
                <section className="search-group">
                  <div className="search-group__title">合集</div>
                  {result.collections.map((c) => (
                    <Link
                      key={`${c.dimension}/${c.value}`}
                      className="search-result"
                      to={`/collections/${encodeURIComponent(c.dimension)}/${encodeURIComponent(c.value)}`}
                      onClick={() => {
                        saveRecent(q.trim())
                        onClose()
                      }}
                    >
                      <span className="search-result__thumb">
                        {c.cover?.thumb_url ? (
                          <img src={apiUrl(c.cover.thumb_url)} alt="" loading="lazy" />
                        ) : (
                          <ImageIcon size={17} strokeWidth={1.6} aria-hidden="true" />
                        )}
                      </span>
                      <span className="search-result__text">
                        <span className="search-result__title">
                          {c.value}
                          <small>{c.count} 张</small>
                        </span>
                        {c.description && (
                          <span className="search-result__sub">{c.description}</span>
                        )}
                      </span>
                      <ChevronRight
                        className="search-result__arrow"
                        size={16}
                        strokeWidth={1.8}
                        aria-hidden="true"
                      />
                    </Link>
                  ))}
                </section>
              )}
              {result.auto_collections.length > 0 && (
                <section className="search-group">
                  <div className="search-group__title">自动整理</div>
                  {result.auto_collections.map((c) => (
                    <Link
                      key={c.id}
                      className="search-result"
                      to={`/auto-collections/${c.id}`}
                      onClick={() => {
                        saveRecent(q.trim())
                        onClose()
                      }}
                    >
                      <span className="search-result__thumb">
                        {c.cover?.thumb_url ? (
                          <img src={apiUrl(c.cover.thumb_url)} alt="" loading="lazy" />
                        ) : (
                          <ImageIcon size={17} strokeWidth={1.6} aria-hidden="true" />
                        )}
                      </span>
                      <span className="search-result__text">
                        <span className="search-result__title">
                          {c.label}
                          <small>{c.count} 张</small>
                        </span>
                        {c.description && (
                          <span className="search-result__sub">{c.description}</span>
                        )}
                      </span>
                      <ChevronRight
                        className="search-result__arrow"
                        size={16}
                        strokeWidth={1.8}
                        aria-hidden="true"
                      />
                    </Link>
                  ))}
                </section>
              )}
              {result.posts.length > 0 && (
                <section className="search-group">
                  <div className="search-group__title">帖子</div>
                  {result.posts.map((p) => (
                    <Link
                      key={p.id}
                      className="search-result"
                      to={`/posts/${p.id}`}
                      onClick={() => {
                        saveRecent(q.trim())
                        onClose()
                      }}
                    >
                      <span className="search-result__thumb">
                        {p.cover?.thumb_url ? (
                          <img src={apiUrl(p.cover.thumb_url)} alt="" loading="lazy" />
                        ) : (
                          <FileText size={17} strokeWidth={1.6} aria-hidden="true" />
                        )}
                      </span>
                      <span className="search-result__text">
                        <span className="search-result__title">
                          {p.title || '未命名帖子'}
                          {p.featured && <small>精选</small>}
                        </span>
                        <span className="search-result__sub">{p.excerpt}</span>
                      </span>
                      <ChevronRight
                        className="search-result__arrow"
                        size={16}
                        strokeWidth={1.8}
                        aria-hidden="true"
                      />
                    </Link>
                  ))}
                </section>
              )}
            </>
          ) : null}
        </div>

        <footer className="search-panel__foot">
          <span className="search-panel__foot-tip">搜索合集、自动整理和帖子</span>
          <span className="search-panel__foot-right">
            <span className="search-panel__foot-tip">
              <kbd>Enter</kbd> 搜索
            </span>
            <span className="search-panel__foot-tip">
              <kbd>Esc</kbd> 关闭
            </span>
          </span>
        </footer>
      </div>
    </div>,
    document.body,
  )
}
