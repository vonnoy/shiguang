import {
  Bookmark,
  BookmarkCheck,
  Check,
  Download,
  Eye,
  EyeOff,
  FileText,
  ListChecks,
  Play,
} from 'lucide-react'
import { memo, useEffect, useRef, useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { interactionApi } from '../api/interactions'
import { thumbTierSrcSet } from '../api/media'
import type { MediaItem, PostRef } from '../api/types'
import { useHide } from './HideProvider'
import { ActionSheet, type ActionSheetItem } from './ui/ActionSheet'
import { useToast } from './ui/Toast'

export function formatDuration(ms: number | null): string {
  if (ms == null) return ''
  const total = Math.max(0, Math.round(ms / 1000))
  const m = Math.floor(total / 60)
  const s = total % 60
  return `${m}:${String(s).padStart(2, '0')}`
}

interface MediaCardProps {
  item: MediaItem & { posts?: PostRef[] }
  /** 从帖子跳到时间轴定位时高亮这张 */
  highlight?: boolean
  /** 多选模式中：点击切换选中 */
  selectionMode?: boolean
  selected?: boolean
  onToggleSelect?: (item: MediaItem) => void
  /** 在长按菜单里选择“多选”时通知时间轴进入多选模式 */
  onEnterSelect?: (item: MediaItem) => void
  /** 首页横向内容架等不支持多选的场景可隐藏“多选”项 */
  hideSelect?: boolean
  /** 告诉浏览器图片的显示宽度（CSS 长度，如 "180px"），配合 srcSet 选择 320/640/1280 缩略图档位 */
  thumbSizes?: string
}

/**
 * 媒体卡片：缩略图渐进加载 + 视频时长角标 + 帖子标记 + 多选圆点。
 * 桌面右键 / 触屏长按（480ms）弹出统一操作菜单：查看、加入片单、下载、不再显示、多选。
 */
export const MediaCard = memo(function MediaCard({
  item,
  highlight = false,
  selectionMode = false,
  selected = false,
  onToggleSelect,
  onEnterSelect,
  hideSelect = false,
  thumbSizes = '240px',
}: MediaCardProps) {
  const navigate = useNavigate()
  const { requestHide, hiddenIds } = useHide()
  const { showToast } = useToast()
  const timerRef = useRef<number | null>(null)
  const suppressClickRef = useRef(false)
  const startRef = useRef<{ x: number; y: number } | null>(null)
  const [pressing, setPressing] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  // 操作菜单第一次打开时才挂载：列表里成百上千张卡片不必各自持有一个 Portal + AnimatePresence
  const [menuMounted, setMenuMounted] = useState(false)
  const [busy, setBusy] = useState(false)
  const [thumbState, setThumbState] = useState<'loading' | 'loaded' | 'error'>('loading')
  const imgRef = useRef<HTMLImageElement>(null)

  const clearPress = () => {
    if (timerRef.current != null) {
      window.clearTimeout(timerRef.current)
      timerRef.current = null
    }
    startRef.current = null
    setPressing(false)
  }

  const openMenu = () => {
    clearPress()
    suppressClickRef.current = true
    setMenuMounted(true)
    setMenuOpen(true)
    try {
      navigator.vibrate?.(8)
    } catch {
      // ignore
    }
  }

  const onPointerDown = (e: React.PointerEvent) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return
    startRef.current = { x: e.clientX, y: e.clientY }
    setPressing(true)
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null
      startRef.current = null
      setPressing(false)
      openMenu()
      // 长按结束后浏览器可能补一个 click，短暂屏蔽掉，防止误进详情
      window.setTimeout(() => {
        suppressClickRef.current = false
      }, 700)
    }, 480)
  }

  const onPointerMove = (e: React.PointerEvent) => {
    const s = startRef.current
    if (!s) return
    const dx = e.clientX - s.x
    const dy = e.clientY - s.y
    if (dx * dx + dy * dy > 100) clearPress() // 手指滑动了 → 不是长按
  }

  const onClick = (e: React.MouseEvent) => {
    if (suppressClickRef.current) {
      e.preventDefault()
      e.stopPropagation()
      suppressClickRef.current = false
      return
    }
    if (selectionMode) {
      e.preventDefault()
      onToggleSelect?.(item)
    }
  }

  const onContextMenu = (e: React.MouseEvent) => {
    e.preventDefault()
    openMenu()
  }

  const togglePick = async () => {
    if (busy) return
    setBusy(true)
    try {
      const res = await interactionApi.togglePick(item.id)
      showToast(res.picked ? '已加入家庭片单' : '已移出家庭片单')
    } catch (e) {
      showToast(`操作失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    } finally {
      setBusy(false)
    }
  }

  const downloadOriginal = () => {
    const a = document.createElement('a')
    a.href = apiUrl(item.file_url)
    a.download = `${item.kind === 'video' ? 'video' : 'photo'}-${item.id}`
    a.rel = 'noopener'
    document.body.appendChild(a)
    a.click()
    a.remove()
    showToast('已开始下载原文件')
  }

  const menuItems: ActionSheetItem[] = [
    {
      key: 'view',
      label: '查看',
      icon: Eye,
      onClick: () => navigate(`/media/${item.id}`),
    },
    {
      key: 'pick',
      label: '加入 / 移出家庭片单',
      description: '家人在家庭页都能看到',
      icon: Bookmark,
      disabled: busy,
      onClick: () => void togglePick(),
    },
    {
      key: 'download',
      label: `下载原${item.kind === 'video' ? '视频' : '图'}`,
      description: '未压缩的原始文件',
      icon: Download,
      onClick: downloadOriginal,
    },
    ...(hideSelect
      ? []
      : [
          {
            key: 'select',
            label: '多选',
            description: '批量收藏、下载或隐藏',
            icon: ListChecks,
            onClick: () => {
              if (onEnterSelect) onEnterSelect(item)
              else onToggleSelect?.(item)
            },
          } as ActionSheetItem,
        ]),
    {
      key: 'hide',
      label: '不再显示这张',
      description: '只在当前设备隐藏，可撤销',
      icon: EyeOff,
      danger: true,
      onClick: () => requestHide(item),
    },
  ]

  const thumb = item.thumb_url ? apiUrl(item.thumb_url) : null
  const thumbSrcSet = thumbTierSrcSet(item.thumb_url)
  const posts = item.posts ?? []

  useEffect(() => {
    setThumbState('loading')
  }, [thumb, item.id])

  // 命中浏览器缓存的图片可能在 React 绑定 onLoad 之前就已经 complete（例如切换排序方向后
  // 重新挂载同一批缩略图），此时 load 事件不会再触发，需要主动按实际状态收尾，避免一直停在骨架屏。
  useEffect(() => {
    if (thumbState !== 'loading' || !thumb) return
    const img = imgRef.current
    if (img?.complete) {
      setThumbState(img.naturalWidth > 0 ? 'loaded' : 'error')
    }
  }, [thumbState, thumb, item.id])

  // 本次会话里刚隐藏掉的：立刻消失，不用等列表刷新。
  // 必须放在所有 Hook 调用之后：提前 return 会让 Hook 调用顺序随 hiddenIds 变化，违反 Rules of Hooks。
  if (hiddenIds.has(item.id)) return null

  return (
    <>
      <Link
        to={`/media/${item.id}`}
        className={`media-card${highlight ? ' is-highlighted' : ''}${pressing ? ' is-pressing' : ''}${selected ? ' is-selected' : ''}${selectionMode ? ' is-selectable' : ''}`}
        aria-label={
          selectionMode
            ? `${selected ? '取消选择' : '选择'}${item.kind === 'video' ? '视频' : '照片'}`
            : `${item.kind === 'video' ? '视频' : '照片'}（长按或右键更多操作）`
        }
        aria-pressed={selectionMode ? selected : undefined}
        data-media-id={item.id}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={clearPress}
        onPointerCancel={clearPress}
        onPointerLeave={clearPress}
        onClick={onClick}
        onContextMenu={onContextMenu}
      >
        {thumb && thumbState !== 'error' ? (
          <>
            <img
              ref={imgRef}
              className={thumbState === 'loading' ? 'is-loading' : 'is-loaded'}
              src={thumb ?? undefined}
              srcSet={thumbSrcSet}
              sizes={thumbSizes}
              alt=""
              loading="lazy"
              decoding="async"
              draggable={false}
              onLoad={() => setThumbState('loaded')}
              onError={() => setThumbState('error')}
            />
            {thumbState === 'loading' && (
              <span className="media-card__skeleton" aria-hidden="true" />
            )}
          </>
        ) : (
          <div className="media-card__placeholder">
            {thumbState === 'error' ? (
              <>
                <svg
                  viewBox="0 0 24 24"
                  width="20"
                  height="20"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden="true"
                >
                  <rect x="3" y="4.5" width="18" height="15" rx="3" />
                  <path d="M4 17l4.5-4 3.5 3 3-2.5L20 17" />
                  <path d="M4 20L20 4" />
                </svg>
                <span>无法加载</span>
              </>
            ) : item.kind === 'video' ? (
              '视频处理中'
            ) : (
              '暂无缩略图'
            )}
          </div>
        )}
        <span className="media-card__scrim" aria-hidden="true" />
        {posts.length > 0 && (
          <span
            className="media-card__post"
            title={`出现在帖子：${posts.map((p) => p.title || '未命名帖子').join('、')}`}
          >
            <FileText size={11} strokeWidth={2} aria-hidden="true" />
            {posts.length > 1 ? `帖子 · ${posts.length}` : '帖子'}
          </span>
        )}
        {item.kind === 'video' && (
          <span className="media-card__badge">
            <Play size={11} fill="currentColor" strokeWidth={0} aria-hidden="true" />
            {formatDuration(item.duration_ms)}
          </span>
        )}
        {selectionMode && (
          <span className={`media-card__check ${selected ? 'is-on' : ''}`} aria-hidden="true">
            {selected && <Check size={14} strokeWidth={3} />}
          </span>
        )}
        {!selectionMode && (
          <span className="media-card__hover-actions" aria-hidden="true">
            {selected ? <BookmarkCheck size={14} /> : null}
          </span>
        )}
      </Link>

      {menuMounted && (
        <ActionSheet
          open={menuOpen}
          onClose={() => setMenuOpen(false)}
          title={item.kind === 'video' ? '视频操作' : '照片操作'}
          items={menuItems}
        />
      )}
    </>
  )
})
