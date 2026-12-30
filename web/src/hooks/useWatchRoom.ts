import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type {
  PlaybackState,
  TvItem,
  WatchAction,
  WatchClientMessage,
  WatchServerMessage,
} from '../api/types'
import { watchApi } from '../api/watch'

export type WatchConnectionStatus = 'connecting' | 'open' | 'reconnecting' | 'error'
export type WatchRole = 'control' | 'follow'

export interface WatchRoomActions {
  next: () => void
  prev: () => void
  play: () => void
  pause: () => void
  seek: (positionMs: number) => void
  select: (index: number) => void
  /** 请求一帧最新状态（断线重连 / 消息积压后对齐） */
  sync: () => void
}

export interface UseWatchRoomResult {
  status: WatchConnectionStatus
  role: WatchRole
  playlist: TvItem[]
  state: PlaybackState | null
  error: string | null
  /** 估算的服务器当前时间（毫秒）：Date.now() + 最近一次广播校准出的钟差 */
  serverNow: () => number
  actions: WatchRoomActions
}

const RECONNECT_BASE_MS = 1000
const RECONNECT_MAX_MS = 5000
/** 连续失败超过该次数后给出「可能已结束」的提示（仍会继续后台重连） */
const RECONNECT_HINT_AFTER = 3

/**
 * 一起看房间的 WebSocket 客户端：
 * - 连接 `/api/watch/rooms/{code}/ws?key=...`，收到 init 后进入 open 状态；
 * - 服务端每次广播 state 时用 `server_now` 校准本地钟差（offsetRef），供进度外推；
 * - 断线后按 1s → 2s → 4s → 5s 退避自动重连，重连成功会重新收到 init 对齐状态；
 * - `actions` 只负责发送指令；是否有控制权由服务端根据 key 在 init.role 里决定。
 */
export function useWatchRoom(code: string | undefined, controlKey?: string): UseWatchRoomResult {
  const [status, setStatus] = useState<WatchConnectionStatus>('connecting')
  const [role, setRole] = useState<WatchRole>('follow')
  const [playlist, setPlaylist] = useState<TvItem[]>([])
  const [state, setState] = useState<PlaybackState | null>(null)
  const [error, setError] = useState<string | null>(null)
  const wsRef = useRef<WebSocket | null>(null)
  const offsetRef = useRef(0)

  const send = useCallback((msg: WatchClientMessage) => {
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(msg))
    }
  }, [])

  useEffect(() => {
    if (!code) {
      setStatus('error')
      setError('缺少房间码')
      return
    }
    let disposed = false
    let retries = 0
    let timer: number | undefined

    const connect = () => {
      if (disposed) return
      setStatus(retries === 0 ? 'connecting' : 'reconnecting')
      let ws: WebSocket
      try {
        ws = new WebSocket(watchApi.wsUrl(code, controlKey))
      } catch {
        setStatus('error')
        setError('无法建立实时连接')
        return
      }
      wsRef.current = ws
      ws.onmessage = (ev) => {
        let msg: WatchServerMessage
        try {
          msg = JSON.parse(String(ev.data)) as WatchServerMessage
        } catch {
          return
        }
        if (msg.type === 'init') {
          setPlaylist(msg.playlist)
          setState(msg.state)
          setRole(msg.role === 'control' ? 'control' : 'follow')
          setStatus('open')
          setError(null)
          retries = 0
          offsetRef.current = msg.server_now - Date.now()
        } else if (msg.type === 'state') {
          setState(msg.state)
          offsetRef.current = msg.server_now - Date.now()
        } else if (msg.type === 'error') {
          setError(msg.message)
        }
      }
      ws.onclose = () => {
        if (disposed) return
        if (wsRef.current === ws) wsRef.current = null
        retries += 1
        setStatus('reconnecting')
        if (retries >= RECONNECT_HINT_AFTER) {
          setError('无法连接放映房间，可能已结束或网络不可用')
        }
        const delay = Math.min(RECONNECT_MAX_MS, RECONNECT_BASE_MS * 2 ** Math.min(retries - 1, 3))
        timer = window.setTimeout(connect, delay)
      }
      ws.onerror = () => {
        // 浏览器随后会触发 onclose，重连统一在 onclose 处理
      }
    }

    connect()
    return () => {
      disposed = true
      if (timer !== undefined) window.clearTimeout(timer)
      const ws = wsRef.current
      wsRef.current = null
      if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
        ws.close()
      }
    }
  }, [code, controlKey])

  const actions = useMemo<WatchRoomActions>(() => {
    const cmd = (action: WatchAction, extra?: { index?: number; position_ms?: number }) =>
      send({ type: 'cmd', action, ...extra })
    return {
      next: () => cmd('next'),
      prev: () => cmd('prev'),
      play: () => cmd('play'),
      pause: () => cmd('pause'),
      seek: (position_ms) => cmd('seek', { position_ms }),
      select: (index) => cmd('select', { index }),
      sync: () => send({ type: 'sync' }),
    }
  }, [send])

  const serverNow = useCallback(() => Date.now() + offsetRef.current, [])

  return { status, role, playlist, state, error, serverNow, actions }
}
