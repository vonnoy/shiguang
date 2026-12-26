import { Copy, ImageOff, Lock, Undo2 } from 'lucide-react'
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { apiUrl } from '../api/client'
import { mediaApi } from '../api/media'
import type { HideReason, MediaItem } from '../api/types'
import { Sheet } from './ui/Sheet'

interface HideContextValue {
  /** 打开“不再显示这张”的底部弹层 */
  requestHide: (item: MediaItem) => void
  /** 本次会话里已经隐藏的媒体 id（立即从界面消失，不用等刷新） */
  hiddenIds: Set<number>
  /** 每隐藏/撤销一次 +1；列表页据此重新拉数据 */
  tick: number
}

const HideContext = createContext<HideContextValue | null>(null)

export function useHide(): HideContextValue {
  const ctx = useContext(HideContext)
  if (!ctx) throw new Error('useHide 必须在 HideProvider 里使用')
  return ctx
}

const REASONS: { id: HideReason; label: string; hint: string; icon: typeof Copy }[] = [
  { id: 'duplicate', label: '重复', hint: '和别的照片差不多', icon: Copy },
  { id: 'ugly', label: '不好看', hint: '拍糊了、表情不好……', icon: ImageOff },
  { id: 'private', label: '不想让某人看到', hint: '只在这台设备上隐藏', icon: Lock },
]

/**
 * 设备维度隐藏的 React 上下文 + 原因选择抽屉 + 可撤销提示。
 * 隐藏只影响当前设备（X-Viewer-Id），不删除原文件；选完原因后可立即「撤销」。
 */
export function HideProvider({ children }: { children: ReactNode }) {
  const [sheetItem, setSheetItem] = useState<MediaItem | null>(null)
  const [hiddenIds, setHiddenIds] = useState<Set<number>>(() => new Set())
  const [tick, setTick] = useState(0)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [undoItem, setUndoItem] = useState<MediaItem | null>(null)
  const undoTimerRef = useRef<number | null>(null)

  const clearUndo = useCallback(() => {
    if (undoTimerRef.current !== null) {
      window.clearTimeout(undoTimerRef.current)
      undoTimerRef.current = null
    }
    setUndoItem(null)
  }, [])

  useEffect(
    () => () => {
      if (undoTimerRef.current !== null) window.clearTimeout(undoTimerRef.current)
    },
    [],
  )

  const requestHide = useCallback((item: MediaItem) => {
    setError(null)
    setSheetItem(item)
  }, [])

  const close = useCallback(() => {
    if (busy) return
    setSheetItem(null)
    setError(null)
  }, [busy])

  const choose = async (reason: HideReason) => {
    if (!sheetItem || busy) return
    setBusy(true)
    setError(null)
    try {
      const item = sheetItem
      await mediaApi.hide(item.id, reason)
      setHiddenIds((prev) => {
        const next = new Set(prev)
        next.add(item.id)
        return next
      })
      setSheetItem(null)
      setTick((n) => n + 1)
      try {
        navigator.vibrate?.(10)
      } catch {
        // ignore
      }
      clearUndo()
      setUndoItem(item)
      undoTimerRef.current = window.setTimeout(() => {
        undoTimerRef.current = null
        setUndoItem(null)
      }, 6000)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const undo = async () => {
    const item = undoItem
    if (!item) return
    clearUndo()
    try {
      await mediaApi.unhide(item.id)
      setHiddenIds((prev) => {
        const next = new Set(prev)
        next.delete(item.id)
        return next
      })
      setTick((n) => n + 1)
    } catch {
      // 撤销失败时保持隐藏状态即可，下次刷新会以服务端为准
    }
  }

  const value = useMemo(() => ({ requestHide, hiddenIds, tick }), [requestHide, hiddenIds, tick])

  return (
    <HideContext.Provider value={value}>
      {children}
      {undoItem && (
        <div className="hide-toast glass" role="status">
          <span>已在这台设备上隐藏</span>
          <button type="button" className="hide-toast__action" onClick={() => void undo()}>
            <Undo2 size={15} strokeWidth={1.9} />
            撤销
          </button>
        </div>
      )}
      <Sheet
        open={sheetItem !== null}
        onClose={close}
        title="不再显示这张？"
        subtitle="只在这台设备上隐藏，不会删除原文件"
        className="hide-sheet"
      >
        {sheetItem && (
          <div className="hide-sheet__preview">
            {sheetItem.thumb_url ? (
              <img src={apiUrl(sheetItem.thumb_url)} alt="" />
            ) : (
              <div className="hide-sheet__thumb-empty" />
            )}
          </div>
        )}
        <div className="hide-sheet__reasons">
          {REASONS.map((r) => {
            const Icon = r.icon
            return (
              <button
                key={r.id}
                type="button"
                className="action-row"
                disabled={busy}
                onClick={() => void choose(r.id)}
              >
                <span className="action-row__icon" aria-hidden="true">
                  <Icon size={19} strokeWidth={1.8} />
                </span>
                <span className="action-row__text">
                  <span className="action-row__label">{r.label}</span>
                  <span className="action-row__desc">{r.hint}</span>
                </span>
              </button>
            )
          })}
        </div>
        {error && <div className="hide-sheet__error">隐藏失败：{error}</div>}
      </Sheet>
    </HideContext.Provider>
  )
}
