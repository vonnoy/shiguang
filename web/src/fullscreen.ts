/**
 * 视频全屏 / 横屏观看：
 * - iPhone Safari：调用原生 `webkitEnterFullscreen()`，系统播放器支持旋转手机横屏
 * - 其他浏览器：对视频容器调用 Fullscreen API，并尽量用 Screen Orientation API 锁定横屏
 *   （Android Chrome / Edge 支持；桌面或不支持的浏览器会忽略，旋转设备本身即可横屏）
 * 注意：必须在用户点击手势的同步调用栈里触发（不要先 await 其它异步操作）。
 */
export async function enterVideoFullscreen(
  video: HTMLVideoElement | null | undefined,
  wrapper?: HTMLElement | null,
): Promise<void> {
  if (!video) return
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent : ''
  const isIOS =
    /iPhone|iPad|iPod/i.test(ua) ||
    (/Macintosh/i.test(ua) && typeof navigator !== 'undefined' && navigator.maxTouchPoints > 1)
  const iosVideo = video as HTMLVideoElement & { webkitEnterFullscreen?: () => void }

  if (isIOS && typeof iosVideo.webkitEnterFullscreen === 'function') {
    try {
      iosVideo.webkitEnterFullscreen()
      return
    } catch {
      // 兜底走 Fullscreen API
    }
  }

  const target = (wrapper ?? video) as HTMLElement & { webkitRequestFullscreen?: () => void }
  try {
    if (typeof target.requestFullscreen === 'function') {
      await target.requestFullscreen()
      const orientation = (typeof screen !== 'undefined' ? screen.orientation : undefined) as
        | (ScreenOrientation & { lock?: (o: 'landscape') => Promise<void>; unlock?: () => void })
        | undefined
      try {
        await orientation?.lock?.('landscape')
      } catch {
        // 不支持锁定方向（如桌面）时忽略
      }
      const onFullscreenChange = () => {
        if (!document.fullscreenElement) {
          document.removeEventListener('fullscreenchange', onFullscreenChange)
          try {
            orientation?.unlock?.()
          } catch {
            // ignore
          }
        }
      }
      document.addEventListener('fullscreenchange', onFullscreenChange)
      return
    }
    if (typeof target.webkitRequestFullscreen === 'function') {
      target.webkitRequestFullscreen()
      return
    }
    if (typeof iosVideo.webkitEnterFullscreen === 'function') {
      iosVideo.webkitEnterFullscreen()
    }
  } catch {
    try {
      iosVideo.webkitEnterFullscreen?.()
    } catch {
      // ignore
    }
  }
}
