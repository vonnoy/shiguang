// 一起看 · 手机端（遥控器 / 跟看）页面：/watch/:code[#k=控制密钥]
// - 链接带 #k= 时是遥控端（可切歌 / 暂停 / 选片 / 视频快进后退），否则是跟看端（只读）
// - 播放进度按服务端权威状态外推（watchPositionMs），视频通过 syncTimeSec 对齐时间线
import {
  ArrowLeft,
  ChevronLeft,
  ChevronRight,
  List,
  Pause,
  Play,
  RotateCcw,
  RotateCw,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { thumbTierUrl } from '../api/media'
import { MediaLoader } from '../components/MediaState'
import { VideoPlayer } from '../components/VideoPlayer'
import { ViewImage } from '../components/ViewImage'
import { useViewUrl } from '../hooks/useViewUrl'
import { useWatchRoom } from '../hooks/useWatchRoom'
import {
  formatWatchTime,
  readControlKeyFromHash,
  watchItemDurationMs,
  watchPositionMs,
} from '../watch'
import '../styles/watch.css'

/** 遥控端视频快进 / 快退步长（毫秒） */
const SEEK_STEP_MS = 10_000

export function WatchPage() {
  const { code } = useParams()
  const navigate = useNavigate()
  // 控制密钥在 # 片段里：只在首次挂载时读取一次
  const controlKey = useMemo(() => readControlKeyFromHash(window.location.hash), [])
  const room = useWatchRoom(code, controlKey)
  const { playlist, state, role, status, error, serverNow, actions } = room
  const canControl = role === 'control'
  const [tick, setTick] = useState(() => Date.now())
  const [showList, setShowList] = useState(false)
  const [muted, setMuted] = useState(false)

  const idx = state?.index ?? 0
  const current = state ? playlist[idx] : undefined
  // TvItem 在 JSON 里是 MediaItem 的扁平扩展（serde flatten）：字段直接挂在 item 上
  const media = current
  const view = useViewUrl(media ?? null)
  const durationMs = watchItemDurationMs(media)
  const playing = state?.playing ?? false
  // 服务端钟差（serverNow() 含 offset）+ 本地 tick 得出当前服务器时间，再外推播放位置
  const positionMs = state
    ? watchPositionMs(state, tick + (serverNow() - Date.now()), durationMs)
    : 0
  const progressPct =
    durationMs && durationMs > 0 ? Math.min(100, Math.max(0, (positionMs / durationMs) * 100)) : 0

  // 播放中每 250ms 刷新一次进度（照片进度条 / 视频对齐时间 / 时间显示）；暂停时不跑定时器
  useEffect(() => {
    if (!playing) return
    const timer = window.setInterval(() => setTick(Date.now()), 250)
    return () => window.clearInterval(timer)
  }, [playing, state?.server_ts, state?.position_ms, state?.index])

  return (
    <div className="watch-page">
      <header className="watch-top">
        <button
          type="button"
          className="watch-top__back"
          onClick={() => navigate('/')}
          aria-label="回到首页"
        >
          <ArrowLeft size={20} />
        </button>
        <div className="watch-top__title">
          <span className="watch-top__brand">拾光 · 一起看</span>
          <span className="watch-top__code">房间 {code}</span>
        </div>
        <span className={`watch-role ${canControl ? 'is-control' : 'is-follow'}`}>
          {canControl ? '遥控器' : '跟看'}
        </span>
        <span
          className={`watch-status ${status === 'open' ? 'is-open' : ''}`}
          role="status"
          aria-label={status === 'open' ? '已连接' : '连接中'}
        >
          {status === 'open' ? '已连接' : status === 'error' ? '未连接' : '连接中…'}
        </span>
      </header>

      {!state ? (
        <div className="watch-empty">
          {error ? (
            <>
              <p className="watch-empty__title">{error}</p>
              <button type="button" className="btn btn--primary" onClick={() => navigate('/')}>
                回到首页
              </button>
            </>
          ) : (
            <MediaLoader label={`正在进入房间 ${code ?? ''}…`} />
          )}
        </div>
      ) : !current || !media ? (
        <div className="watch-empty">
          <p className="watch-empty__title">这个房间还没有照片或视频</p>
        </div>
      ) : (
        <>
          <main className="watch-stage">
            {media.kind === 'video' ? (
              view.ready ? (
                <VideoPlayer
                  key={media.id}
                  className="watch-player"
                  videoClassName="watch-player__video"
                  src={view.url}
                  poster={thumbTierUrl(media.thumb_url, 640) ?? undefined}
                  paused={!playing}
                  muted={muted}
                  controls={false}
                  keyboard={false}
                  preload="auto"
                  syncTimeSec={positionMs / 1000}
                />
              ) : (
                <div
                  className="watch-pending"
                  style={
                    media.thumb_url
                      ? { backgroundImage: `url(${apiUrl(media.thumb_url)})` }
                      : undefined
                  }
                >
                  <MediaLoader
                    label={
                      view.failed
                        ? (view.error ?? '预览准备失败')
                        : typeof view.progress === 'number'
                          ? `正在准备视频… ${view.progress}%`
                          : '正在准备视频…'
                    }
                  />
                </div>
              )
            ) : (
              <ViewImage
                item={media}
                className="watch-photo"
                alt={current.caption || '照片'}
                loading="eager"
              />
            )}
            {current.caption && <div className="watch-caption">{current.caption}</div>}
          </main>

          <footer className="watch-controls">
            <div className="watch-progress" aria-hidden="true">
              <span className="watch-progress__fill" style={{ width: `${progressPct}%` }} />
            </div>
            {!canControl && <div className="watch-hint">跟看中 · 由遥控端控制播放</div>}
            {canControl && error && (
              <div className="watch-hint watch-hint--error" role="alert">
                {error}
              </div>
            )}
            <div className="watch-bar">
              <button
                type="button"
                className="watch-btn"
                aria-label="上一张"
                disabled={!canControl}
                onClick={() => actions.prev()}
              >
                <ChevronLeft size={22} />
              </button>
              {media.kind === 'video' && (
                <button
                  type="button"
                  className="watch-btn watch-btn--ghost"
                  aria-label="后退 10 秒"
                  disabled={!canControl}
                  onClick={() => actions.seek(Math.max(0, positionMs - SEEK_STEP_MS))}
                >
                  <RotateCcw size={19} />
                </button>
              )}
              <button
                type="button"
                className="watch-btn watch-btn--main"
                aria-label={playing ? '暂停' : '播放'}
                disabled={!canControl}
                onClick={() => (playing ? actions.pause() : actions.play())}
              >
                {playing ? (
                  <Pause size={24} fill="currentColor" />
                ) : (
                  <Play size={24} fill="currentColor" />
                )}
              </button>
              {media.kind === 'video' && (
                <button
                  type="button"
                  className="watch-btn watch-btn--ghost"
                  aria-label="前进 10 秒"
                  disabled={!canControl}
                  onClick={() =>
                    actions.seek(
                      durationMs
                        ? Math.min(durationMs, positionMs + SEEK_STEP_MS)
                        : positionMs + SEEK_STEP_MS,
                    )
                  }
                >
                  <RotateCw size={19} />
                </button>
              )}
              <button
                type="button"
                className="watch-btn"
                aria-label="下一张"
                disabled={!canControl}
                onClick={() => actions.next()}
              >
                <ChevronRight size={22} />
              </button>
              <span className="watch-spacer" />
              {media.kind === 'video' && (
                <button
                  type="button"
                  className="watch-btn watch-btn--ghost"
                  aria-label={muted ? '取消静音' : '静音'}
                  onClick={() => setMuted((m) => !m)}
                >
                  {muted ? <VolumeX size={20} /> : <Volume2 size={20} />}
                </button>
              )}
              <button
                type="button"
                className="watch-btn watch-btn--ghost"
                aria-label="片单"
                onClick={() => setShowList(true)}
              >
                <List size={20} />
              </button>
            </div>
            <div className="watch-meta">
              <span aria-label="播放进度序号">
                {idx + 1} / {playlist.length}
              </span>
              {media.kind === 'video' ? (
                <span>
                  {formatWatchTime(positionMs)}
                  {durationMs ? ` / ${formatWatchTime(durationMs)}` : ''}
                </span>
              ) : (
                <span>照片</span>
              )}
            </div>
          </footer>
        </>
      )}

      {showList && (
        <div className="watch-sheet" role="dialog" aria-label="放映片单">
          <button
            type="button"
            className="watch-sheet__mask"
            aria-label="关闭片单"
            onClick={() => setShowList(false)}
          />
          <div className="watch-sheet__panel">
            <div className="watch-sheet__head">
              <span>放映片单（{playlist.length}）</span>
              <button
                type="button"
                className="watch-sheet__close"
                onClick={() => setShowList(false)}
                aria-label="关闭片单"
              >
                <X size={18} />
              </button>
            </div>
            <div className="watch-sheet__list">
              {playlist.map((item, i) => (
                <button
                  key={`${item.id}-${i}`}
                  type="button"
                  className={`watch-sheet__item ${i === idx ? 'is-current' : ''}`}
                  disabled={!canControl}
                  onClick={() => {
                    actions.select(i)
                    setShowList(false)
                  }}
                >
                  {item.thumb_url ? (
                    <img
                      src={thumbTierUrl(item.thumb_url, 320) ?? apiUrl(item.thumb_url)}
                      alt=""
                      loading="lazy"
                    />
                  ) : (
                    <span className="watch-sheet__thumb-empty" aria-hidden="true" />
                  )}
                  <span className="watch-sheet__item-text">
                    <span className="watch-sheet__item-title">
                      {item.caption || `第 ${i + 1} 张`}
                    </span>
                    <span className="watch-sheet__item-sub">
                      {i + 1} · {item.kind === 'video' ? '视频' : '照片'}
                    </span>
                  </span>
                  {i === idx && <span className="watch-sheet__now">播放中</span>}
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
