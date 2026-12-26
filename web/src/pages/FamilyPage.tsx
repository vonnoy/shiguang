import { Bookmark, Heart, Images, MessageCircle, Play, X } from 'lucide-react'
import { motion } from 'motion/react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { interactionApi } from '../api/interactions'
import type { FamilyActivityItem, FamilyPick } from '../api/types'
import { BackButton } from '../components/IconButtons'
import { useToast } from '../components/ui/Toast'
import { formatDateTime } from '../format'
import { useScrollRestoration } from '../hooks/useScrollRestoration'

function actorLabel(actor: string): string {
  const a = actor.trim()
  if (!a) return '家人'
  // 回应/片单的 actor 是设备标识（UUID 等）：不直接展示一串随机字符
  if (a.length > 16 || /^[0-9a-f-]{20,}$/i.test(a)) return '一位家人'
  return a
}

function activityText(item: FamilyActivityItem): string {
  if (item.kind === 'comment') return item.body ?? ''
  if (item.kind === 'reaction') return `用 ${item.emoji ?? '❤️'} 回应了`
  if (item.kind === 'pick') return '加入了家庭片单'
  return ''
}

function activityTarget(item: FamilyActivityItem): string {
  if (item.target_type === 'post') return `/posts/${item.target_id}`
  return `/media/${item.media_id ?? item.target_id}`
}

/** 家庭页：上半部分家庭片单，下半部分家庭动态（最近评论 / 回应 / 加入片单）。 */
export function FamilyPage() {
  const navigate = useNavigate()
  const { showToast } = useToast()
  const [picks, setPicks] = useState<FamilyPick[] | null>(null)
  const [activity, setActivity] = useState<FamilyActivityItem[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busyId, setBusyId] = useState<number | null>(null)
  const scrollRef = useRef<HTMLDivElement>(null)
  useScrollRestoration(scrollRef, { ready: picks !== null && activity !== null })

  const load = useCallback(() => {
    setError(null)
    Promise.all([interactionApi.picks(), interactionApi.activity()])
      .then(([p, a]) => {
        setPicks(p)
        setActivity(a.items)
      })
      .catch((e: unknown) => {
        setPicks((prev) => prev ?? [])
        setActivity((prev) => prev ?? [])
        setError(e instanceof Error ? e.message : String(e))
      })
  }, [])

  useEffect(() => {
    load()
  }, [load])

  const removePick = async (item: FamilyPick) => {
    setBusyId(item.id)
    try {
      await interactionApi.togglePick(item.id)
      setPicks((prev) => (prev ? prev.filter((p) => p.id !== item.id) : prev))
      showToast('已移出家庭片单')
    } catch (e) {
      showToast(`操作失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    } finally {
      setBusyId(null)
    }
  }

  return (
    <div className="timeline family-page">
      <header className="topbar">
        <BackButton onClick={() => navigate('/')} label="回到回忆流" />
        <div className="topbar__spacer" />
        <span className="topbar__title">家庭</span>
      </header>
      <div className="timeline__scroll" ref={scrollRef}>
        <div className="family-wrap">
          <header className="family-head">
            <h1 className="family-title">家庭</h1>
            <p className="family-sub">家人一起收藏的照片、留下的回应和话语，都在这里慢慢聚起来。</p>
          </header>

          {error && <div className="state state--error">{error}</div>}

          <motion.section
            className="family-section"
            aria-label="家庭片单"
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28 }}
          >
            <div className="family-section__head">
              <div className="family-section__title-wrap">
                <span className="family-section__icon" aria-hidden="true">
                  <Heart size={17} strokeWidth={1.9} />
                </span>
                <h2 className="family-section__title">家庭片单</h2>
                <span className="family-section__count">{picks?.length ?? 0}</span>
              </div>
              <span className="family-section__hint">在媒体详情的「互动」里点“加入片单”</span>
            </div>

            {picks === null ? (
              <div className="family-skeleton">
                {Array.from({ length: 4 }, (_, i) => (
                  <div key={i} className="family-skeleton__card glass" />
                ))}
              </div>
            ) : picks.length === 0 ? (
              <div className="family-empty glass">
                <Images size={28} strokeWidth={1.5} aria-hidden="true" />
                <div className="family-empty__title">片单还是空的</div>
                <p>打开任意照片或视频，点顶部的「互动」→「加入片单」，就能收藏到这里。</p>
                <Link to="/" className="btn btn--primary">
                  去回忆里看看
                </Link>
              </div>
            ) : (
              <div className="family-picks">
                {picks.map((item) => (
                  <motion.div
                    key={item.id}
                    className="family-pick glass"
                    layout
                    initial={{ opacity: 0, scale: 0.97 }}
                    animate={{ opacity: 1, scale: 1 }}
                    transition={{ duration: 0.22 }}
                  >
                    <Link
                      to={`/media/${item.id}`}
                      className="family-pick__thumb"
                      aria-label={`查看 #${item.id}`}
                    >
                      {item.thumb_url ? (
                        <img src={apiUrl(item.thumb_url)} alt="" loading="lazy" />
                      ) : (
                        <span className="media-card__placeholder">
                          {item.kind === 'video' ? '视频' : '无图'}
                        </span>
                      )}
                      {item.kind === 'video' && (
                        <span className="family-pick__play" aria-hidden="true">
                          <Play size={12} fill="currentColor" strokeWidth={0} />
                        </span>
                      )}
                    </Link>
                    <div className="family-pick__info">
                      <div className="family-pick__time">{formatDateTime(item.taken_at)}</div>
                      <div className="family-pick__meta" title={item.added_by}>
                        <Heart size={12} strokeWidth={2} aria-hidden="true" />
                        {actorLabel(item.added_by)} · {formatDateTime(item.created_at)}
                      </div>
                    </div>
                    <button
                      type="button"
                      className="icon-btn icon-btn--sm family-pick__remove"
                      disabled={busyId === item.id}
                      onClick={() => void removePick(item)}
                      aria-label="移出家庭片单"
                      title="移出家庭片单"
                    >
                      <X size={16} strokeWidth={2} />
                    </button>
                  </motion.div>
                ))}
              </div>
            )}
          </motion.section>

          <motion.section
            className="family-section"
            aria-label="家庭动态"
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.32, delay: 0.05 }}
          >
            <div className="family-section__head">
              <div className="family-section__title-wrap">
                <span className="family-section__icon" aria-hidden="true">
                  <MessageCircle size={17} strokeWidth={1.9} />
                </span>
                <h2 className="family-section__title">家庭动态</h2>
                <span className="family-section__count">{activity?.length ?? 0}</span>
              </div>
              <span className="family-section__hint">最近的留言、回应与收藏</span>
            </div>

            {activity === null ? (
              <div className="family-activity">
                {Array.from({ length: 4 }, (_, i) => (
                  <div
                    key={i}
                    className="family-activity__item glass family-activity__item--skeleton"
                  />
                ))}
              </div>
            ) : activity.length === 0 ? (
              <div className="family-empty glass">
                <MessageCircle size={28} strokeWidth={1.5} aria-hidden="true" />
                <div className="family-empty__title">还没有家庭动态</div>
                <p>打开照片或在帖子下方留言、点表情回应，家人的互动会出现在这里。</p>
              </div>
            ) : (
              <div className="family-activity">
                {activity.map((item, idx) => {
                  const Icon =
                    item.kind === 'comment'
                      ? MessageCircle
                      : item.kind === 'reaction'
                        ? Heart
                        : Bookmark
                  return (
                    <motion.div
                      key={`${item.kind}-${item.target_type}-${item.target_id}-${item.created_at}-${idx}`}
                      className="family-activity__item glass"
                      initial={{ opacity: 0, y: 8 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={{ duration: 0.22, delay: Math.min(idx, 6) * 0.025 }}
                    >
                      <span className={`family-activity__icon is-${item.kind}`} aria-hidden="true">
                        <Icon size={17} strokeWidth={1.9} />
                      </span>
                      <div className="family-activity__main">
                        <div className="family-activity__line">
                          <span className="family-activity__actor">{actorLabel(item.actor)}</span>
                          <span className="family-activity__action">{activityText(item)}</span>
                        </div>
                        {item.target_title && (
                          <div className="family-activity__target">{item.target_title}</div>
                        )}
                        <div className="family-activity__time">
                          {formatDateTime(item.created_at)}
                        </div>
                      </div>
                      <Link
                        to={activityTarget(item)}
                        className="family-activity__thumb"
                        aria-label="查看相关内容"
                      >
                        {item.thumb_url ? (
                          <img src={apiUrl(item.thumb_url)} alt="" loading="lazy" />
                        ) : (
                          <span className="family-activity__thumb-fallback">
                            {item.target_type === 'post' ? '帖子' : '回忆'}
                          </span>
                        )}
                      </Link>
                    </motion.div>
                  )
                })}
              </div>
            )}
          </motion.section>
        </div>
      </div>
    </div>
  )
}
