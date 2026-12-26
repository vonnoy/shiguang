// @vitest-environment jsdom
import { act, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { FeedItem, MediaItem } from '../../api/types'

const picks = vi.fn()
const togglePick = vi.fn()
const hide = vi.fn()
const unhide = vi.fn()

vi.mock('../../api/interactions', () => ({
  interactionApi: {
    picks: (...args: unknown[]) => picks(...args),
    togglePick: (...args: unknown[]) => togglePick(...args),
  },
}))

vi.mock('../../api/media', () => ({
  mediaApi: {
    hide: (...args: unknown[]) => hide(...args),
    unhide: (...args: unknown[]) => unhide(...args),
  },
}))

import { useMediaSelection } from './useMediaSelection'

function media(id: number): MediaItem {
  return {
    id,
    kind: 'photo',
    file_url: `/api/media/${id}/file`,
    thumb_url: `/api/media/${id}/thumb`,
  } as unknown as MediaItem
}

function feed(): FeedItem[] {
  return [
    { type: 'media', ...media(1) } as unknown as FeedItem,
    { type: 'media', ...media(2) } as unknown as FeedItem,
    { type: 'post', id: 9 } as unknown as FeedItem,
  ]
}

describe('useMediaSelection', () => {
  const reloadFeed = vi.fn()
  const reloadHome = vi.fn()
  const showToast = vi.fn()

  beforeEach(() => {
    vi.clearAllMocks()
    picks.mockResolvedValue([])
    togglePick.mockResolvedValue({ picked: true })
    hide.mockResolvedValue(undefined)
    unhide.mockResolvedValue(undefined)
  })

  function setup() {
    return renderHook(() => useMediaSelection({ items: feed(), reloadFeed, reloadHome, showToast }))
  }

  it('进入多选并切换选中，退出后清空', () => {
    const { result } = setup()
    expect(result.current.selectionMode).toBe(false)

    act(() => result.current.enterSelect(media(1)))
    expect(result.current.selectionMode).toBe(true)
    expect(result.current.selectedIds.has(1)).toBe(true)

    act(() => result.current.toggleSelect(media(1)))
    expect(result.current.selectedIds.has(1)).toBe(false)
    // 即使集合空了，只要还在选择模式就保持操作栏
    expect(result.current.selectionMode).toBe(true)

    act(() => result.current.toggleSelect(media(2)))
    act(() => result.current.exitSelect())
    expect(result.current.selectionMode).toBe(false)
    expect(result.current.selectedIds.size).toBe(0)
  })

  it('批量加入片单只对尚未加入的调用 togglePick', async () => {
    picks.mockResolvedValue([{ id: 1 }])
    const { result } = setup()
    act(() => {
      result.current.enterSelect(media(1))
      result.current.toggleSelect(media(2))
    })
    await act(async () => {
      await result.current.batchPick()
    })
    expect(togglePick).toHaveBeenCalledTimes(1)
    expect(togglePick).toHaveBeenCalledWith(2)
    expect(showToast).toHaveBeenCalledWith('已把 1 张加入家庭片单')
    expect(result.current.selectionMode).toBe(false)
  })

  it('批量隐藏后提供可撤销的 toast，撤销会调用 unhide 并刷新', async () => {
    const { result } = setup()
    act(() => result.current.enterSelect(media(1)))
    await act(async () => {
      await result.current.batchHide()
    })
    expect(hide).toHaveBeenCalledWith(1, 'private')
    expect(reloadFeed).toHaveBeenCalled()
    expect(reloadHome).toHaveBeenCalled()
    const [message, opts] = showToast.mock.calls[0]
    expect(message).toContain('已在这台设备上隐藏 1 张')
    expect(opts.actionLabel).toBe('撤销')

    await act(async () => {
      await opts.onAction()
    })
    expect(unhide).toHaveBeenCalledWith(1)
    expect(showToast).toHaveBeenCalledWith('已撤销隐藏')
  })

  it('批量下载触发每个原文件的下载并退出选择', () => {
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    const { result } = setup()
    act(() => {
      result.current.enterSelect(media(1))
      result.current.toggleSelect(media(2))
    })
    act(() => result.current.batchDownload())
    expect(clickSpy).toHaveBeenCalledTimes(2)
    expect(showToast).toHaveBeenCalledWith('已开始下载 2 个原文件')
    expect(result.current.selectionMode).toBe(false)
    clickSpy.mockRestore()
  })

  it('隐藏失败时提示错误并保持选择', async () => {
    hide.mockRejectedValue(new Error('boom'))
    const { result } = setup()
    act(() => result.current.enterSelect(media(1)))
    await act(async () => {
      await result.current.batchHide()
    })
    await waitFor(() => {
      expect(showToast).toHaveBeenCalledWith('隐藏失败：boom', { tone: 'danger' })
    })
    expect(result.current.selectionMode).toBe(true)
  })
})
