// 全屏与画中画：进入 / 退出全屏、切换画中画，以及跟踪浏览器状态变化。
//
// 浏览器只提供「请求全屏 / 请求画中画」的方法，状态得靠事件反过来告诉我们：
//   - fullscreenchange：用户按 Esc 退出全屏也会触发，所以全屏状态要听事件而不是自己记；
//   - enter/leavepictureinpicture：用户点系统画中画窗口的关闭按钮同样会触发。
import { type RefObject, useCallback, useEffect, useState } from 'react'
import { enterVideoFullscreen } from '../../fullscreen'
import { PIP_SUPPORTED } from './types'

interface UseFullscreenPipOptions {
  videoRef: RefObject<HTMLVideoElement | null>
  /** 播放器根节点（全屏的是整个根节点，控制条才能一起全屏） */
  rootRef: RefObject<HTMLDivElement | null>
}

export function useFullscreenPip({ videoRef, rootRef }: UseFullscreenPipOptions) {
  const [fullscreen, setFullscreen] = useState(false)
  const [pipActive, setPipActive] = useState(false)

  const toggleFullscreen = useCallback(() => {
    const v = videoRef.current
    const root = rootRef.current
    if (!v) return
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {})
      return
    }
    void enterVideoFullscreen(v, root)
  }, [videoRef, rootRef])

  const togglePip = useCallback(async () => {
    const v = videoRef.current
    if (!v || !PIP_SUPPORTED) return
    try {
      if (document.pictureInPictureElement) await document.exitPictureInPicture()
      else await v.requestPictureInPicture()
    } catch {
      // 浏览器拒绝时忽略
    }
  }, [videoRef])

  // 画中画状态：以 <video> 元素上的事件为准
  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    const onEnter = () => setPipActive(true)
    const onLeave = () => setPipActive(false)
    v.addEventListener('enterpictureinpicture', onEnter)
    v.addEventListener('leavepictureinpicture', onLeave)
    return () => {
      v.removeEventListener('enterpictureinpicture', onEnter)
      v.removeEventListener('leavepictureinpicture', onLeave)
    }
  }, [videoRef])

  // 全屏状态：只有「全屏的就是本播放器根节点」时才算我们的全屏
  useEffect(() => {
    const onFs = () => setFullscreen(document.fullscreenElement === rootRef.current)
    document.addEventListener('fullscreenchange', onFs)
    return () => {
      document.removeEventListener('fullscreenchange', onFs)
    }
  }, [rootRef])

  return { fullscreen, pipActive, toggleFullscreen, togglePip }
}
