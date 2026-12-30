import { AnimatePresence, motion } from 'motion/react'
import QRCode from 'qrcode'
import { useCallback, useEffect, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { discoverApi } from '../api/discover'
import { thumbTierUrl } from '../api/media'
import type { TvPlaylist } from '../api/types'
import { watchApi } from '../api/watch'
import { MediaErrorPanel, MediaLoader } from '../components/MediaState'
import { VideoPlayer } from '../components/VideoPlayer'
import { WeatherIcon } from '../components/WeatherIcon'
import { useCurrentWeather } from '../hooks/useCurrentWeather'
import { useViewUrl } from '../hooks/useViewUrl'
import { useWatchRoom } from '../hooks/useWatchRoom'
import { pickInviteBase, watchItemDurationMs, watchPositionMs } from '../watch'
import { TvControls } from './tv/TvControls'
import { useTvInput } from './tv/useTvInput'
import '../styles/watch.css'

/** 照片停留时长（毫秒）；同步放映房间由服务端按同样节奏自动翻页 */
const PHOTO_MS = 8000
/** 视频最长播放时长（播完或到这个时长自动翻页） */
const VIDEO_MAX_MS = 60000

interface RoomInfo {
  code: string
  controlKey: string
  lanUrls: string[]
}

/**
 * `/tv` 客厅电视模式（独立全屏页，不加载天气 canvas / 光标光晕 / 隐藏弹层）。
 * - 回忆屏保：那年今日 → 精选 → 合集 混合轮播（或切单一来源）
 * - 照片 8 秒自动翻（Ken Burns 缓慢缩放），视频播完 / 60 秒自动翻
 * - 遥控键位：← → 切换，空格暂停，Enter 呼出/隐藏控制栏，1~4 切来源，M 静音，F 全屏，Esc 退出（回首页）
 * - 60 秒无操作进入屏保态：隐藏所有控件，只留时间
 * - 一起看：点控制栏「一起看」创建同步放映房间，显示 6 位房间码 + 二维码；
 *   手机扫码成为遥控器，电视与手机按服务端权威时间线同步（晚加入从中途接入）
 * 输入处理在 ./tv/useTvInput，控制栏在 ./tv/TvControls。
 */
export function TvPage() {
  const navigate = useNavigate()
  const [source, setSource] = useState('auto')
  const [playlist, setPlaylist] = useState<TvPlaylist | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [index, setIndex] = useState(0)
  const [paused, setPaused] = useState(
    () => window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  )
  const [muted, setMuted] = useState(true)
  const [uiVisible, setUiVisible] = useState(true)
  const [idle, setIdle] = useState(false)
  const [now, setNow] = useState(() => new Date())

  // ---- 一起看房间状态 ----
  const [room, setRoom] = useState<RoomInfo | null>(null)
  const [roomBusy, setRoomBusy] = useState(false)
  const [roomError, setRoomError] = useState<string | null>(null)
  const [showRoomPanel, setShowRoomPanel] = useState(false)
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const roomWatch = useWatchRoom(room?.code, room?.controlKey)

  // 房间初始化（收到 WS init）后，播放内容与状态完全由房间权威状态驱动；之前沿用本机轮播
  const roomState = room ? roomWatch.state : null
  const inRoom = room !== null
  const roomControl = inRoom && roomWatch.role === 'control'
  const items = roomState ? roomWatch.playlist : (playlist?.items ?? [])
  const currentIndex = roomState ? roomState.index : index
  const current = items[currentIndex]
  const pausedNow = roomState ? !roomState.playing : paused
  const view = useViewUrl(current)
  const weather = useCurrentWeather()

  // 同步放映下的播放位置外推（500ms 刷新一次，用于进度条 / 视频时间线对齐）
  const [tick, setTick] = useState(() => Date.now())
  const roomPlaying = roomState?.playing ?? false
  useEffect(() => {
    if (!roomPlaying) return
    const t = window.setInterval(() => setTick(Date.now()), 500)
    return () => window.clearInterval(t)
  }, [roomPlaying, roomState?.server_ts, roomState?.position_ms, roomState?.index])
  const syncedPosMs = roomState
    ? watchPositionMs(
        roomState,
        tick + (roomWatch.serverNow() - Date.now()),
        watchItemDurationMs(current),
      )
    : 0
  const syncedPhotoPct =
    current?.kind === 'photo' && PHOTO_MS > 0 ? Math.min(1, Math.max(0, syncedPosMs / PHOTO_MS)) : 0
  const videoSyncSec = roomState && current?.kind === 'video' ? syncedPosMs / 1000 : undefined

  // 拉片单
  useEffect(() => {
    let cancelled = false
    setPlaylist(null)
    setError(null)
    discoverApi
      .tvPlaylist(source)
      .then((p) => {
        if (!cancelled) {
          setPlaylist(p)
          setIndex(0)
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [source])

  // 时钟
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 1000)
    return () => window.clearInterval(t)
  }, [])

  const leaveRoom = useCallback(() => {
    setRoom(null)
    setShowRoomPanel(false)
    setQrDataUrl(null)
    setCopied(false)
    setRoomError(null)
    setIndex(0)
  }, [])

  // 切换了来源（1-4 键 / 控制栏按钮）：房间片单是创建时的快照，先结束一起看再切换
  const changeSource = useCallback(
    (next: string) => {
      if (room) leaveRoom()
      setSource(next)
    },
    [room, leaveRoom],
  )

  const go = useCallback(
    (delta: number) => {
      if (room) {
        if (!roomControl) return
        if (delta > 0) roomWatch.actions.next()
        else roomWatch.actions.prev()
        return
      }
      if (items.length === 0) return
      setIndex((i) => (i + delta + items.length) % items.length)
    },
    [room, roomControl, roomWatch.actions, items.length],
  )

  const togglePause = useCallback(() => {
    if (room) {
      if (!roomControl) return
      const st = roomWatch.state
      if (!st) return
      if (st.playing) roomWatch.actions.pause()
      else roomWatch.actions.play()
      return
    }
    setPaused((p) => !p)
  }, [room, roomControl, roomWatch.state, roomWatch.actions])

  const toggleMute = useCallback(() => setMuted((m) => !m), [])

  const { showUi, toggleFullscreen, onPointerDown, onPointerUp, onPointerCancel } = useTvInput({
    go,
    uiVisible,
    idle,
    setUiVisible,
    setIdle,
    togglePause,
    setMuted,
    setSource: changeSource,
  })

  // 照片自动翻页（同步放映时由服务端时间线驱动，本机不再计时）
  useEffect(() => {
    if (inRoom || paused || !current || current.kind === 'video' || !view.ready) return
    const timer = window.setTimeout(() => go(1), PHOTO_MS)
    return () => window.clearTimeout(timer)
  }, [inRoom, currentIndex, paused, current, go, view.ready])

  // 视频超时自动翻页（同步放映时由服务端按 duration_ms 驱动）
  useEffect(() => {
    if (inRoom || !current || current.kind !== 'video' || !view.ready || paused) return
    const timer = window.setTimeout(() => go(1), VIDEO_MAX_MS)
    return () => window.clearTimeout(timer)
  }, [inRoom, currentIndex, current, go, view.ready, paused])

  // ---- 一起看：创建房间 / 二维码 / 邀请链接 ----
  const startOrToggleRoom = useCallback(async () => {
    if (room) {
      setShowRoomPanel((v) => !v)
      return
    }
    setRoomBusy(true)
    setRoomError(null)
    try {
      const res = await watchApi.create(source)
      setRoom({ code: res.code, controlKey: res.control_key, lanUrls: res.lan_urls })
      setShowRoomPanel(true)
      setCopied(false)
    } catch (e) {
      setRoomError(e instanceof Error ? e.message : String(e))
    } finally {
      setRoomBusy(false)
    }
  }, [room, source])

  const inviteBase = room ? pickInviteBase(window.location.origin, room.lanUrls) : ''
  const inviteUrl = room ? watchApi.inviteUrl(inviteBase, room.code, room.controlKey) : ''
  const followUrl = room ? watchApi.followUrl(inviteBase, room.code) : ''

  useEffect(() => {
    if (!inviteUrl) {
      setQrDataUrl(null)
      return
    }
    let alive = true
    QRCode.toDataURL(inviteUrl, {
      width: 360,
      margin: 1,
      color: { dark: '#0b0f17', light: '#ffffff' },
    })
      .then((url) => {
        if (alive) setQrDataUrl(url)
      })
      .catch(() => {
        if (alive) setQrDataUrl(null)
      })
    return () => {
      alive = false
    }
  }, [inviteUrl])

  const copyInvite = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(inviteUrl)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 2000)
    } catch {
      // 非安全上下文没有 clipboard API：用户可直接选中输入框里的链接复制
    }
  }, [inviteUrl])

  const hh = String(now.getHours()).padStart(2, '0')
  const mm = String(now.getMinutes()).padStart(2, '0')
  const dateText = `${now.getMonth() + 1}月${now.getDate()}日 星期${'日一二三四五六'[now.getDay()]}`
  const showUiClass = uiVisible && !idle ? 'is-ui' : ''
  const thumbStyle = (url: string | null) =>
    url ? { backgroundImage: `url(${thumbTierUrl(url, 1280)})` } : undefined

  return (
    <div
      className={`tv ${showUiClass} ${idle ? 'is-idle' : ''}`}
      onPointerMove={showUi}
      onPointerDown={onPointerDown}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerCancel}
    >
      <AnimatePresence initial={false}>
        {current?.thumb_url && (
          <motion.div
            key={`bg-${current.id}`}
            className="tv__backdrop"
            style={{ backgroundImage: `url(${thumbTierUrl(current.thumb_url, 1280)})` }}
            initial={{ opacity: 0 }}
            animate={{ opacity: 0.85 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 1.1, ease: 'easeOut' }}
          />
        )}
      </AnimatePresence>

      <div className="tv__stage">
        {error ? (
          <div className="state state--error tv__state">加载失败：{error}</div>
        ) : playlist === null && !roomState ? (
          <div className="state tv__state">正在准备回忆…</div>
        ) : !current ? (
          <div className="state tv__state">还没有照片或视频</div>
        ) : (
          <AnimatePresence initial={false} mode="sync">
            <motion.div
              key={current.id}
              className="tv__slide"
              initial={{ opacity: 0, scale: 1.04 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 1.012, transition: { duration: 0.75, ease: 'easeOut' } }}
              transition={{
                opacity: { duration: 0.9, ease: 'easeOut' },
                scale: { duration: 1.5, ease: [0.16, 1, 0.3, 1] },
              }}
            >
              {view.failed ? (
                <div className="tv__pending" style={thumbStyle(current.thumb_url)}>
                  <MediaErrorPanel
                    icon={current.kind === 'photo' ? 'photo' : 'video'}
                    title="回忆加载失败"
                    description={view.error}
                    onRetry={view.retry}
                  />
                </div>
              ) : !view.ready ? (
                <div className="tv__pending" style={thumbStyle(current.thumb_url)}>
                  <MediaLoader
                    label={
                      typeof view.progress === 'number'
                        ? `正在准备这张回忆… ${view.progress}%`
                        : '正在准备这张回忆…'
                    }
                  />
                </div>
              ) : current.kind === 'video' ? (
                <VideoPlayer
                  key={current.id}
                  className="tv__video-wrap"
                  videoClassName="tv__media tv__media--video"
                  src={view.url}
                  poster={thumbTierUrl(current.thumb_url, 1280) ?? undefined}
                  autoPlay={!pausedNow}
                  paused={pausedNow}
                  muted={muted}
                  controls={false}
                  keyboard={false}
                  preload="auto"
                  syncTimeSec={videoSyncSec}
                  onEnded={() => {
                    // 同步放映由服务端按 duration_ms 统一翻页，本机不再重复 go(1)
                    if (!inRoom) go(1)
                  }}
                />
              ) : (
                <img
                  key={current.id}
                  className="tv__media tv__media--photo"
                  src={view.url}
                  alt=""
                  draggable={false}
                />
              )}
            </motion.div>
          </AnimatePresence>
        )}
      </div>

      {!pausedNow && current && current.kind === 'photo' && view.ready && (
        <div
          key={roomState ? 'tv-progress-room' : `tv-progress-${currentIndex}`}
          className={`tv__progress ${roomState ? 'tv__progress--synced' : ''}`}
          style={
            roomState
              ? { transform: `scaleX(${syncedPhotoPct})` }
              : { animationDuration: `${PHOTO_MS}ms` }
          }
        />
      )}

      <div className="tv__top">
        <span className="tv__brand">拾光</span>
        {current?.caption && <span className="tv__caption">{current.caption}</span>}
        {room && !showRoomPanel && (
          <button
            type="button"
            className="tv-room-badge"
            onClick={() => setShowRoomPanel(true)}
            aria-label="显示一起看邀请二维码"
          >
            一起看 · 房间 {room.code}
            {roomWatch.status !== 'open' ? ' · 连接中…' : ''}
          </button>
        )}
      </div>

      {pausedNow && (
        <div className="tv__paused" aria-label="已暂停">
          <svg viewBox="0 0 24 24" width="30" height="30" fill="currentColor" aria-hidden="true">
            <rect x="6.5" y="4.5" width="4" height="15" rx="1.2" />
            <rect x="13.5" y="4.5" width="4" height="15" rx="1.2" />
          </svg>
        </div>
      )}

      <div className="tv__clock">
        <div className="tv__clock-time">
          {hh}:{mm}
        </div>
        <div className="tv__clock-date">{dateText}</div>
        <div
          className="tv__clock-weather"
          aria-label={`天气：${weather.label}${weather.temperature != null ? ` ${weather.temperature} 度` : ''}`}
        >
          <WeatherIcon weather={weather.weather} size={18} />
          {weather.temperature != null && (
            <span className="tv__weather-temp">{weather.temperature}°</span>
          )}
          <span className="tv__weather-label">{weather.label}</span>
        </div>
      </div>

      {(playlist || roomState) && items.length > 0 && (
        <div className="tv__count">
          {currentIndex + 1} / {items.length}
        </div>
      )}

      <TvControls
        source={source}
        onSource={changeSource}
        onPrev={() => go(-1)}
        onNext={() => go(1)}
        paused={pausedNow}
        onTogglePause={togglePause}
        muted={muted}
        onToggleMute={toggleMute}
        onToggleFullscreen={toggleFullscreen}
        onExit={() => navigate('/')}
        roomActive={inRoom}
        roomBusy={roomBusy}
        onToggleRoom={() => void startOrToggleRoom()}
      />

      <span className="tv__hint" aria-hidden="true">
        ← → 切换 · 空格 暂停 · 1-4 来源 · M 静音 · F 全屏 · Esc 退出
      </span>

      {roomError && (
        <div className="tv-room-error glass" role="alert">
          {roomError}
        </div>
      )}

      {room && showRoomPanel && (
        <div className="tv-room-panel" role="dialog" aria-label="一起看邀请">
          <div className="tv-room-panel__card">
            <button
              type="button"
              className="tv-room-panel__close"
              onClick={() => setShowRoomPanel(false)}
              aria-label="收起邀请面板"
            >
              ×
            </button>
            <div className="tv-room-panel__qr">
              {qrDataUrl ? (
                <img src={qrDataUrl} alt="手机扫码获得遥控权" />
              ) : (
                <span className="tv-room-panel__qr-loading">生成中…</span>
              )}
            </div>
            <div className="tv-room-panel__info">
              <div className="tv-room-panel__eyebrow">一起看 · 同步放映</div>
              <div className="tv-room-panel__code" aria-label="房间码">
                {room.code}
              </div>
              <p className="tv-room-panel__lead">手机扫码：获得遥控权，可以切歌、暂停、选片</p>
              <p className="tv-room-panel__hint">
                直接打开 <code>{followUrl}</code> 仅跟看
              </p>
              <input
                className="watch-invite-url"
                readOnly
                value={inviteUrl}
                aria-label="遥控邀请链接"
                onFocus={(e) => e.currentTarget.select()}
              />
              <div className="tv-room-panel__actions">
                <button
                  type="button"
                  className="btn btn--primary"
                  onClick={() => void copyInvite()}
                >
                  {copied ? '已复制' : '复制遥控链接'}
                </button>
                <button type="button" className="btn" onClick={() => setShowRoomPanel(false)}>
                  继续放映
                </button>
                <button type="button" className="btn" onClick={leaveRoom}>
                  结束一起看
                </button>
              </div>
              {roomWatch.error && (
                <p className="tv-room-panel__error" role="alert">
                  {roomWatch.error}
                </p>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
