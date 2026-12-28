// @vitest-environment jsdom
import { fireEvent, render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { VideoPlayerImpl } from './VideoPlayerImpl'

describe('VideoPlayerImpl', () => {
  it('收到 playing 事件后隐藏中央大播放按钮', () => {
    const { container } = render(<VideoPlayerImpl src="a.mp4" />)
    const video = container.querySelector('video') as HTMLVideoElement
    expect(container.querySelector('.vp__big-play')).not.toBeNull()

    fireEvent.playing(video)
    expect(container.querySelector('.vp__big-play')).toBeNull()
  })

  it('timeupdate 时视频实际在播也会同步播放状态（兜底漏发 play 事件）', () => {
    const { container } = render(<VideoPlayerImpl src="a.mp4" />)
    const video = container.querySelector('video') as HTMLVideoElement
    Object.defineProperty(video, 'paused', { value: false, configurable: true })
    expect(container.querySelector('.vp__big-play')).not.toBeNull()

    fireEvent.timeUpdate(video)
    expect(container.querySelector('.vp__big-play')).toBeNull()
  })
})
