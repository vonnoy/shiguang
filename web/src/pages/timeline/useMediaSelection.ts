// 时间轴多选：进入 / 切换 / 退出，以及批量加片单、批量下载、批量隐藏（隐藏支持撤销）。
//
// 这是一个自定义 Hook（约定以 use 开头的普通函数）：
//   - 内部用 useState 保存「是否多选」「选中了哪些 id」；
//   - 调用方（Timeline 组件）在组件里调用 useMediaSelection({...})，
//     每次渲染都会拿到最新的 selectionMode / selectedIds / 回调函数。
//   - 回调里 setSelectedIds 传的是「新 Set」，而不是原地 add/delete——React 靠引用变化判断
//     状态有没有变，原地修改不会触发重新渲染。
import { useCallback, useMemo, useState } from 'react'
import { interactionApi } from '../../api/interactions'
import { mediaApi } from '../../api/media'
import type { FeedItem, MediaItem } from '../../api/types'
import type { useToast } from '../../components/ui/Toast'

/** 从 useToast() 推导出 showToast 的参数类型，避免在这里重复写一份签名 */
type ShowToast = ReturnType<typeof useToast>['showToast']

interface UseMediaSelectionOptions {
  /** 当前混合流里的全部条目（媒体 + 帖子），用来把选中的 id 映射回完整的 MediaItem */
  items: FeedItem[]
  /** 重新拉取时间轴流（隐藏成功后刷新） */
  reloadFeed: () => void
  /** 重新拉取首页聚合（隐藏成功后刷新） */
  reloadHome: () => void
  showToast: ShowToast
}

export function useMediaSelection({
  items,
  reloadFeed,
  reloadHome,
  showToast,
}: UseMediaSelectionOptions) {
  const [selectedIds, setSelectedIds] = useState<Set<number>>(() => new Set())
  const [selecting, setSelecting] = useState(false)

  // id → 媒体条目 的索引：批量操作时按选中的 id 取回完整数据；帖子不参与多选
  const mediaItemsById = useMemo(() => {
    const map = new Map<number, MediaItem>()
    for (const it of items) {
      if (it.type === 'media') map.set(it.id, it)
    }
    return map
  }, [items])

  // 只要「进入过多选」或「选中集合非空」就算多选模式（后者兜底，防止状态不同步时操作栏消失）
  const selectionMode = selecting || selectedIds.size > 0

  // 稳定引用（useCallback 空依赖 = 整个生命周期同一个函数）：
  // 配合 MediaCard 的 React.memo，翻页追加 / 多选变化时未受影响的卡片不会重渲染。
  const enterSelect = useCallback((item: MediaItem) => {
    setSelecting(true)
    setSelectedIds((prev) => new Set(prev).add(item.id))
  }, [])
  const toggleSelect = useCallback((item: MediaItem) => {
    setSelectedIds((prev) => {
      const next = new Set(prev)
      if (next.has(item.id)) next.delete(item.id)
      else next.add(item.id)
      return next
    })
  }, [])

  const exitSelect = useCallback(() => {
    setSelecting(false)
    setSelectedIds(new Set())
  }, [])

  /** 把当前选中的 id 集合展开成 MediaItem 数组（过滤掉已不在 current items 里的 id） */
  const selectedMedia = useCallback(
    () =>
      Array.from(selectedIds)
        .map((id) => mediaItemsById.get(id))
        .filter((x): x is MediaItem => !!x),
    [selectedIds, mediaItemsById],
  )

  /** 批量加入家庭片单：先查已有片单，只对还没加入的调用 togglePick，避免取消掉已收藏的 */
  const batchPick = async () => {
    const list = selectedMedia()
    if (list.length === 0) return
    try {
      const current = new Set((await interactionApi.picks()).map((p) => p.id))
      const toAdd = list.filter((it) => !current.has(it.id))
      if (toAdd.length === 0) {
        showToast('选中的照片都已在家庭片单中')
      } else {
        await Promise.all(toAdd.map((it) => interactionApi.togglePick(it.id)))
        showToast(`已把 ${toAdd.length} 张加入家庭片单`)
      }
      exitSelect()
    } catch (e) {
      showToast(`加入片单失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    }
  }

  /** 批量下载原文件：动态创建一个隐藏 <a download> 逐个触发浏览器下载 */
  const batchDownload = () => {
    const list = selectedMedia()
    if (list.length === 0) return
    for (const it of list) {
      const a = document.createElement('a')
      a.href = it.file_url
      a.download = `${it.kind === 'video' ? 'video' : 'photo'}-${it.id}`
      a.rel = 'noopener'
      document.body.appendChild(a)
      a.click()
      a.remove()
    }
    showToast(`已开始下载 ${list.length} 个原文件`)
    exitSelect()
  }

  /** 批量在这台设备上隐藏；toast 里带「撤销」按钮，点撤销会调用 unhide 恢复 */
  const batchHide = async () => {
    const list = selectedMedia()
    if (list.length === 0) return
    try {
      await Promise.all(list.map((it) => mediaApi.hide(it.id, 'private')))
      exitSelect()
      reloadFeed()
      reloadHome()
      try {
        navigator.vibrate?.(10)
      } catch {
        // ignore
      }
      showToast(`已在这台设备上隐藏 ${list.length} 张`, {
        actionLabel: '撤销',
        duration: 6500,
        onAction: async () => {
          try {
            await Promise.all(list.map((it) => mediaApi.unhide(it.id)))
            reloadFeed()
            reloadHome()
            showToast('已撤销隐藏')
          } catch {
            showToast('撤销失败，请刷新页面重试', { tone: 'danger' })
          }
        },
      })
    } catch (e) {
      showToast(`隐藏失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    }
  }

  return {
    selectionMode,
    selectedIds,
    enterSelect,
    toggleSelect,
    exitSelect,
    batchPick,
    batchDownload,
    batchHide,
  }
}
