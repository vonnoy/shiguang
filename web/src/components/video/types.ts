// 播放器公共类型与纯函数。
export interface VideoPlayerProps {
  src: string
  poster?: string
  autoPlay?: boolean
  loop?: boolean
  /** 受控静音；不传则由播放器内部控制 */
  muted?: boolean
  /** 受控暂停；不传则由播放器内部控制 */
  paused?: boolean
  /**
   * 外部同步时间（秒，一起看同步放映用）：与当前播放位置偏差超过 1.2 秒时校正 currentTime；
   * 不传则不干预播放进度。
   */
  syncTimeSec?: number | null
  preload?: 'auto' | 'metadata' | 'none'
  /** 外层容器 class（用于各页面的尺寸/圆角布局） */
  className?: string
  /** video 元素 class（沿用页面原有媒体样式） */
  videoClassName?: string
  /** 是否显示内置控制层，默认 true；false 时用于外部已有控制条的轮播场景 */
  controls?: boolean
  /** 是否启用键盘快捷键，默认 true */
  keyboard?: boolean
  initialVolume?: number
  defaultPlaybackRate?: number
  onEnded?: () => void
  onPlayingChange?: (playing: boolean) => void
}

export const PIP_SUPPORTED =
  typeof document !== 'undefined' &&
  Boolean(document.pictureInPictureEnabled) &&
  typeof HTMLVideoElement !== 'undefined' &&
  'requestPictureInPicture' in HTMLVideoElement.prototype

export const SPEEDS = [1, 1.25, 1.5, 2]
export const HIDE_DELAY_MS = 2600
export const DOUBLE_TAP_MS = 300
export const SEEK_STEP = 5
export const DOUBLE_TAP_SEEK = 10

export function formatTime(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return '0:00'
  const total = Math.floor(sec)
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`
    : `${m}:${String(s).padStart(2, '0')}`
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v))
}

export function isIOS(): boolean {
  if (typeof navigator === 'undefined') return false
  const ua = navigator.userAgent
  return /iPhone|iPad|iPod/i.test(ua) || (/Macintosh/i.test(ua) && navigator.maxTouchPoints > 1)
}
