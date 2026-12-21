import { useEffect, useRef, useState } from 'react'
import { interactionApi } from '../api/interactions'
import type { InteractionSummary } from '../api/types'
import { formatDateTime } from '../format'

export const REACTION_EMOJIS = ['❤️', '😂', '👍', '😮', '🎉', '👏']

const REACTION_LABELS: Record<string, string> = {
  '❤️': '喜欢',
  '😂': '好笑',
  '👍': '赞',
  '😮': '惊喜',
  '🎉': '庆祝',
  '👏': '鼓掌',
}

const NICK_KEY = 'shiguang.nickname'

function loadNickname(): string {
  try {
    return window.localStorage.getItem(NICK_KEY) ?? ''
  } catch {
    return ''
  }
}

function avatarTone(name: string): number {
  let sum = 0
  for (const ch of name || '家') sum += ch.codePointAt(0) ?? 0
  return sum % 6
}

function initialOf(name: string): string {
  const clean = name.trim()
  if (!clean) return '家'
  return Array.from(clean)[0]?.toUpperCase() ?? '家'
}

function formatRelative(unixSec: number): string {
  const diff = Math.max(0, Math.floor(Date.now() / 1000 - unixSec))
  if (diff < 60) return '刚刚'
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`
  if (diff < 86400 * 7) return `${Math.floor(diff / 86400)} 天前`
  return formatDateTime(unixSec)
}

export interface InteractionPanelProps {
  targetType: 'post' | 'media'
  targetId: number
  /** 媒体详情：显示"加入家庭片单"按钮 */
  showPick?: boolean
  picked?: boolean | null
  onPickChange?: (picked: boolean) => void
  /** sheet = 底部/弹层形式；inline = 帖子页内嵌卡片 */
  variant?: 'inline' | 'sheet'
  showHeader?: boolean
}

/** 家庭互动：表情回应、留言与家庭片单。 */
export function InteractionPanel({
  targetType,
  targetId,
  showPick = false,
  picked,
  onPickChange,
  variant = 'inline',
  showHeader = true,
}: InteractionPanelProps) {
  const [summary, setSummary] = useState<InteractionSummary | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [nick, setNick] = useState(loadNickname)
  const [body, setBody] = useState('')
  const [busy, setBusy] = useState(false)
  const [reacting, setReacting] = useState<string | null>(null)
  const [picking, setPicking] = useState(false)
  const listRef = useRef<HTMLDivElement>(null)
  const scrollAfterPostRef = useRef(false)

  useEffect(() => {
    let alive = true
    setSummary(null)
    setError(null)
    interactionApi
      .summary(targetType, targetId)
      .then((s) => {
        if (alive) setSummary(s)
      })
      .catch((e: unknown) => {
        if (alive) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      alive = false
    }
  }, [targetType, targetId])

  // 自己发出留言后，把列表滚到底部看到新留言
  useEffect(() => {
    if (!scrollAfterPostRef.current) return
    scrollAfterPostRef.current = false
    const el = listRef.current
    if (el) el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' })
  }, [summary?.comments.length])

  const toggleReaction = async (emoji: string) => {
    if (reacting) return
    setReacting(emoji)
    setError(null)
    try {
      const next = await interactionApi.toggleReaction(targetType, targetId, emoji)
      setSummary(next)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setReacting(null)
    }
  }

  const submitComment = async (e: React.FormEvent) => {
    e.preventDefault()
    const text = body.trim()
    if (!text || busy) return
    setBusy(true)
    setError(null)
    try {
      const comment = await interactionApi.addComment(targetType, targetId, nick.trim(), text)
      scrollAfterPostRef.current = true
      setSummary((prev) => (prev ? { ...prev, comments: [...prev.comments, comment] } : prev))
      setBody('')
      try {
        window.localStorage.setItem(NICK_KEY, nick.trim())
      } catch {
        // ignore
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  const togglePick = async () => {
    if (picking) return
    setPicking(true)
    setError(null)
    try {
      const res = await interactionApi.togglePick(targetId)
      onPickChange?.(res.picked)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setPicking(false)
    }
  }

  const reactionCount = (emoji: string) =>
    summary?.reactions.find((r) => r.emoji === emoji)?.count ?? 0
  const mine = summary?.my_reactions ?? []
  const comments = summary?.comments ?? []
  const displayNick = nick.trim() || '家人'

  return (
    <section className={`social social--${variant}`} aria-label="家庭互动">
      {showHeader && (
        <header className="social__head">
          <div className="social__heading">
            <span className="social__eyebrow">家庭互动</span>
            <h3 className="social__title">留言与回应</h3>
          </div>
          <span className="social__badge">
            {comments.length > 0 ? `${comments.length} 条留言` : '还没有留言'}
          </span>
        </header>
      )}

      <div className="social-bar">
        <div className="social-reactions" role="group" aria-label="表情回应">
          {REACTION_EMOJIS.map((emoji) => {
            const count = reactionCount(emoji)
            const active = mine.includes(emoji)
            return (
              <button
                key={emoji}
                type="button"
                className={`social-reaction ${active ? 'is-active' : ''}`}
                onClick={() => void toggleReaction(emoji)}
                disabled={reacting !== null}
                aria-pressed={active}
                aria-label={`${active ? '取消' : '添加'}${REACTION_LABELS[emoji] ?? '回应'} ${
                  count ? `，当前 ${count} 个` : ''
                }`}
                title={`${REACTION_LABELS[emoji] ?? '回应'}${active ? '（点击取消）' : ''}`}
              >
                <span className="social-reaction__emoji" aria-hidden="true">
                  {emoji}
                </span>
                {count > 0 && (
                  <span className="social-reaction__count" aria-hidden="true">
                    {count}
                  </span>
                )}
              </button>
            )
          })}
        </div>
        {showPick && (
          <button
            type="button"
            className={`social-pick ${picked ? 'is-active' : ''}`}
            onClick={() => void togglePick()}
            disabled={picking}
            aria-pressed={!!picked}
            title={picked ? '从家庭片单移除' : '加入家庭片单'}
          >
            <svg
              viewBox="0 0 24 24"
              width="15"
              height="15"
              fill={picked ? 'currentColor' : 'none'}
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M6 4h12a1 1 0 0 1 1 1v15l-7-4-7 4V5a1 1 0 0 1 1-1z" />
            </svg>
            <span>{picked ? '已在片单' : '加入片单'}</span>
          </button>
        )}
      </div>

      {error && (
        <div className="social-error" role="alert">
          {error}
        </div>
      )}

      <div className="social-list-wrap">
        {comments.length > 0 && (
          <div className="social-list-head">
            <span>留言</span>
            <span className="social-list-head__count">{comments.length}</span>
          </div>
        )}
        <div className="social-list" ref={listRef} aria-live="polite">
          {!summary ? (
            <div className="social-skeleton" aria-label="加载互动内容">
              <div className="social-skeleton__row">
                <span className="social-skeleton__avatar" />
                <span className="social-skeleton__lines" />
              </div>
              <div className="social-skeleton__row">
                <span className="social-skeleton__avatar" />
                <span className="social-skeleton__lines" />
              </div>
            </div>
          ) : comments.length === 0 ? (
            <div className="social-empty">
              <svg
                viewBox="0 0 24 24"
                width="26"
                height="26"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
                strokeLinejoin="round"
                aria-hidden="true"
              >
                <path d="M20 12.5a7.5 7.5 0 0 1-7.5 7.5H5l-2 2V12.5A7.5 7.5 0 0 1 10.5 5h2A7.5 7.5 0 0 1 20 12.5z" />
                <path d="M8.5 11.5h7M8.5 14.5h4" />
              </svg>
              <span>还没有留言，写下第一句吧</span>
            </div>
          ) : (
            comments.map((c) => (
              <article key={c.id} className="social-comment">
                <span
                  className={`social-avatar social-avatar--${avatarTone(c.author)}`}
                  aria-hidden="true"
                >
                  {initialOf(c.author)}
                </span>
                <div className="social-comment__main">
                  <div className="social-comment__meta">
                    <span className="social-comment__author">{c.author}</span>
                    <time
                      className="social-comment__time"
                      dateTime={new Date(c.created_at * 1000).toISOString()}
                      title={formatDateTime(c.created_at)}
                    >
                      {formatRelative(c.created_at)}
                    </time>
                  </div>
                  <p className="social-comment__body">{c.body}</p>
                </div>
              </article>
            ))
          )}
        </div>
      </div>

      <form className="social-composer" onSubmit={(e) => void submitComment(e)}>
        <span
          className={`social-avatar social-avatar--${avatarTone(displayNick)} social-avatar--composer`}
          aria-hidden="true"
        >
          {initialOf(displayNick)}
        </span>
        <div className="social-composer__box">
          <input
            className="social-composer__nick"
            value={nick}
            onChange={(e) => setNick(e.target.value)}
            maxLength={30}
            placeholder="你的称呼（可选）"
            aria-label="你的称呼"
          />
          <div className="social-composer__entry">
            <input
              className="social-composer__input"
              value={body}
              onChange={(e) => setBody(e.target.value)}
              maxLength={500}
              placeholder="写一句给家人的话…"
              aria-label="留言内容"
            />
            <button
              type="submit"
              className="social-composer__send"
              disabled={busy || !body.trim()}
              aria-label="发送留言"
              title="发送留言"
            >
              <svg
                viewBox="0 0 24 24"
                width="18"
                height="18"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
                aria-hidden="true"
              >
                <path d="M12 19V5" />
                <path d="M6 11l6-6 6 6" />
              </svg>
            </button>
          </div>
        </div>
      </form>
    </section>
  )
}
