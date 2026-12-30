/** 一起看（同步放映）纯函数：与服务端 WATCH_PHOTO_MS 对齐的播放时间线计算。 */
import type { PlaybackState } from './api/types'

/** 同步放映里照片的停留时长（毫秒），与后端 `service::watch::WATCH_PHOTO_MS` 一致 */
export const WATCH_PHOTO_MS = 8_000

/**
 * 按服务端权威状态外推当前位置（毫秒）：
 * playing 时 = position_ms + (serverNow - server_ts)，否则冻结在 position_ms；
 * 结果夹在 [0, durationMs]（durationMs 未知/为 0 时不夹上界）。
 */
export function watchPositionMs(
  state: PlaybackState,
  serverNow: number,
  durationMs: number | null,
): number {
  const elapsed = state.playing ? Math.max(0, serverNow - state.server_ts) : 0
  const pos = Math.max(0, state.position_ms + elapsed)
  return durationMs && durationMs > 0 ? Math.min(pos, durationMs) : pos
}

/** 当前条目的播放时长（毫秒）：照片固定 8s；视频取 duration_ms（未知返回 null → 不自动翻页） */
export function watchItemDurationMs(
  item: { kind: string; duration_ms: number | null } | null | undefined,
): number | null {
  if (!item) return null
  if (item.kind === 'video') {
    return item.duration_ms && item.duration_ms > 0 ? item.duration_ms : null
  }
  return WATCH_PHOTO_MS
}

/**
 * 选择生成二维码 / 邀请链接用的访问基地址：
 * 电视若用 localhost / 127.0.0.1 打开，手机扫码访问不到，优先改用服务器探测到的局域网地址；
 * 其它情况（电视本身就是通过局域网 IP / 域名访问）沿用当前 origin。
 */
export function pickInviteBase(origin: string, lanUrls: string[]): string {
  try {
    const host = new URL(origin).hostname
    const isLocal = host === 'localhost' || host === '127.0.0.1' || host === '::1'
    if (isLocal) {
      const http = lanUrls.find((u) => u.startsWith('http://'))
      if (http) return http
      if (lanUrls[0]) return lanUrls[0]
    }
  } catch {
    // origin 不合法时原样返回
  }
  return origin
}

/** 从页面 URL 的 # 片段里读取控制密钥（`#k=...`） */
export function readControlKeyFromHash(hash: string): string | undefined {
  const raw = hash.replace(/^#/, '')
  if (!raw) return undefined
  const params = new URLSearchParams(raw)
  return params.get('k') || undefined
}

/** 毫秒 → "m:ss"（遥控端视频进度展示） */
export function formatWatchTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const m = Math.floor(total / 60)
  const s = total % 60
  return `${m}:${String(s).padStart(2, '0')}`
}
