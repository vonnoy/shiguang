// 播放器按需加载：调用方仍从 '../components/VideoPlayer' 引入，chunk 在首次渲染视频时加载。
import { Suspense, lazy } from 'react'
import type { VideoPlayerProps } from './video/types'

export type { VideoPlayerProps }

const VideoPlayerImpl = lazy(() =>
  import('./video/VideoPlayerImpl').then((m) => ({ default: m.VideoPlayerImpl })),
)

export function VideoPlayer(props: VideoPlayerProps) {
  return (
    <Suspense fallback={<div className={`vp ${props.className ?? ''}`} aria-hidden="true" />}>
      <VideoPlayerImpl {...props} />
    </Suspense>
  )
}
