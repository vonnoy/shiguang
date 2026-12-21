import { useCallback, useEffect, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { AnimatePresence, motion } from 'motion/react'
import { apiUrl } from '../api/client'
import { discoverApi } from '../api/discover'
import type { TvItem, TvPlaylist } from '../api/types'
import { useViewUrl } from '../hooks/useViewUrl'
import { VideoPlayer } from '../components/VideoPlayer'
import { MediaErrorPanel, MediaLoader } from '../components/MediaState'
import { WeatherIcon } from '../components/WeatherIcon'
import { useCurrentWeather } from '../hooks/useCurrentWeather'
import { TvControls } from './tv/TvControls'
import { useTvInput } from './tv/useTvInput'

/** 照片停留时长（毫秒） */
const PHOTO_MS = 8000
/** 视频最长播放时长（播完或到这个时长自动翻页） */
const VIDEO_MAX_MS = 60000
/**
 * 高像素照片阈值：超过这个像素数后不再对图片做缩放动画（Ken Burns / 进出场缩放），
 * 只做纯透明度交叉淡入。很多电视盒子 GPU 显存很小，大图叠加多层 transform + 全屏模糊背景时
 * 合成层瓦片会被回收，画面会出现黑色网格闪烁。
 */
const HEAVY_PHOTO_PIXELS = 6_000_000

function isHeavyPhoto(item: TvItem | undefined): boolean {
  if (!item || item.kind !== 'photo') return false
  const px = (item.width ?? 0) * (item.height ?? 0)
  // 宽高未知时按重图处理（稳妥优先）
  return px === 0 || px > HEAVY_PHOTO_PIXELS
}

/**
 * `/tv` 客厅电视模式（独立全屏页，不加载天气 canvas / 光标光晕 / 隐藏弹层）。
 * - 回忆屏保：那年今日 → 精选 → 合集 混合轮播（或切单一来源）
 * - 照片 8 秒自动翻（Ken Burns 缓慢缩放），视频播完 / 60 秒自动翻
 * - 遥控键位：← → 切换，空格暂停，Enter 呼出/隐藏控制栏，1~4 切来源，M 静音，F 全屏，Esc 退出（回首页）
 * - 60 秒无操作进入屏保态：隐藏所有控件，只留时间
 * 输入处理在 ./tv/useTvInput，控制栏在 ./tv/TvControls。
 */
export function TvPage() {
  const navigate = useNavigate()
  const [source, setSource] = useState('auto')
  const [playlist, setPlaylist] = useState<TvPlaylist | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [index, setIndex] = useState(0)
  const [paused, setPaused] = useState(() =>
    window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  )
  const [muted, setMuted] = useState(true)
  const [uiVisible, setUiVisible] = useState(true)
  const [idle, setIdle] = useState(false)
  const [now, setNow] = useState(() => new Date())

  const items = playlist?.items ?? []
  const current = items[index]
  const view = useViewUrl(current)
  const weather = useCurrentWeather()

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

  const go = useCallback(
    (delta: number) => {
      if (items.length === 0) return
      setIndex((i) => (i + delta + items.length) % items.length)
    },
    [items.length],
  )

  const {
    showUi,
    toggleFullscreen,
    onPointerDown,
    onPointerUp,
    onPointerCancel,
  } = useTvInput({
    go,
    uiVisible,
    idle,
    setUiVisible,
    setIdle,
    setPaused,
    setMuted,
    setSource,
  })

  // 照片自动翻页
  useEffect(() => {
    if (paused || !current || current.kind === 'video' || !view.ready) return
    const timer = window.setTimeout(() => go(1), PHOTO_MS)
    return () => window.clearTimeout(timer)
  }, [index, paused, current, go, view.ready])

  useEffect(() => {
    if (!current || current.kind !== 'video' || !view.ready || paused) return
    const timer = window.setTimeout(() => go(1), VIDEO_MAX_MS)
    return () => window.clearTimeout(timer)
  }, [index, current, go, view.ready, paused])

  const hh = String(now.getHours()).padStart(2, '0')
  const mm = String(now.getMinutes()).padStart(2, '0')
  const dateText = `${now.getMonth() + 1}月${now.getDate()}日 星期${'日一二三四五六'[now.getDay()]}`
  const showUiClass = uiVisible && !idle ? 'is-ui' : ''
  // 大图：纯透明度过渡（不缩放），避免 TV 硬件 GPU 掉瓦片
  const stillPhoto = isHeavyPhoto(current)
  const thumbStyle = (url: string | null) =>
    url ? { backgroundImage: `url(${apiUrl(url)})` } : undefined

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
            style={{ backgroundImage: `url(${apiUrl(current.thumb_url)})` }}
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
        ) : playlist === null ? (
          <div className="state tv__state">正在准备回忆…</div>
        ) : !current ? (
          <div className="state tv__state">还没有照片或视频</div>
        ) : (
          <AnimatePresence initial={false} mode="sync">
            <motion.div
              key={current.id}
              className={`tv__slide ${stillPhoto ? 'tv__slide--still' : ''}`}
              initial={stillPhoto ? { opacity: 0 } : { opacity: 0, scale: 1.04 }}
              animate={stillPhoto ? { opacity: 1 } : { opacity: 1, scale: 1 }}
              exit={
                stillPhoto
                  ? { opacity: 0, transition: { duration: 0.55, ease: 'easeOut' } }
                  : { opacity: 0, scale: 1.012, transition: { duration: 0.75, ease: 'easeOut' } }
              }
              transition={
                stillPhoto
                  ? { opacity: { duration: 0.6, ease: 'easeOut' } }
                  : {
                      opacity: { duration: 0.9, ease: 'easeOut' },
                      scale: { duration: 1.5, ease: [0.16, 1, 0.3, 1] },
                    }
              }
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
                  poster={current.thumb_url ? apiUrl(current.thumb_url) : undefined}
                  autoPlay={!paused}
                  paused={paused}
                  muted={muted}
                  controls={false}
                  keyboard={false}
                  preload="auto"
                  onEnded={() => go(1)}
                />
              ) : (
                <img
                  key={current.id}
                  className="tv__media tv__media--photo"
                  src={view.url}
                  alt=""
                  decoding="async"
                  draggable={false}
                />
              )}
            </motion.div>
          </AnimatePresence>
        )}
      </div>

      {!paused && current && current.kind === 'photo' && view.ready && (
        <div key={`tv-progress-${index}`} className="tv__progress" style={{ animationDuration: `${PHOTO_MS}ms` }} />
      )}

      <div className="tv__top">
        <span className="tv__brand">拾光</span>
        {current?.caption && <span className="tv__caption">{current.caption}</span>}
      </div>

      {paused && (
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

      {playlist && items.length > 0 && (
        <div className="tv__count">
          {index + 1} / {items.length}
        </div>
      )}

      <TvControls
        source={source}
        onSource={setSource}
        onPrev={() => go(-1)}
        onNext={() => go(1)}
        paused={paused}
        onTogglePause={() => setPaused((p) => !p)}
        muted={muted}
        onToggleMute={() => setMuted((m) => !m)}
        onToggleFullscreen={toggleFullscreen}
        onExit={() => navigate('/')}
      />

      <span className="tv__hint" aria-hidden="true">
        ← → 切换 · 空格 暂停 · 1-4 来源 · M 静音 · F 全屏 · Esc 退出
      </span>
    </div>
  )
}
