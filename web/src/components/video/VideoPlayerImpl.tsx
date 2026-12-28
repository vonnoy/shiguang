// 播放器渲染：video 元素 + 自绘控制层。
import { MediaErrorPanel, MediaLoader } from '../MediaState'
import type { VideoPlayerProps } from './types'
import { DOUBLE_TAP_SEEK, formatTime, PIP_SUPPORTED } from './types'
import { useVideoPlayer } from './useVideoPlayer'

export function VideoPlayerImpl(props: VideoPlayerProps) {
  const {
    src,
    poster,
    autoPlay = false,
    loop = false,
    muted,
    preload = 'metadata',
    videoClassName,
    controls = true,
    keyboard = true,
  } = props
  const {
    rootRef,
    videoRef,
    progressRef,
    playing,
    mutedState,
    volume,
    duration,
    waiting,
    failed,
    rate,
    dragging,
    hoverTime,
    fullscreen,
    pipActive,
    seekHint,
    togglePlay,
    cycleSpeed,
    toggleMute,
    changeVolume,
    togglePip,
    toggleFullscreen,
    wakeControls,
    scheduleHide,
    syncPlayState,
    updateBuffered,
    onProgressDown,
    onProgressMove,
    finishProgress,
    setHoverTime,
    setFailed,
    setWaiting,
    onEndedRef,
    lastVolumeRef,
    draggingRef,
    ios,
    displayTime,
    progressRatio,
    bufferedRatio,
    previewRatio,
    rootClass,
    onRootPointerDown,
    onRootPointerUp,
    onRootKeyDown,
    pointerDownRef,
    interactingRef,
    setUiVisible,
    setDuration,
    setCurrentTime,
    setMutedState,
    setVolume,
    setRate,
  } = useVideoPlayer(props)

  return (
    <div
      ref={rootRef}
      className={rootClass}
      tabIndex={keyboard && controls ? 0 : undefined}
      role="region"
      aria-label="视频播放器"
      onPointerDown={onRootPointerDown}
      onPointerUp={onRootPointerUp}
      onPointerCancel={() => {
        pointerDownRef.current = null
      }}
      onPointerMove={() => {
        if (controls) wakeControls()
      }}
      onPointerLeave={() => {
        if (controls && !dragging) scheduleHide(1200)
      }}
      onDoubleClick={(e) => {
        if (!controls) return
        const target = e.target as HTMLElement | null
        if (target?.closest('.vp__controls, button, input, a')) return
        toggleFullscreen()
      }}
      onKeyDown={onRootKeyDown}
      onFocus={(e) => {
        // 仅键盘焦点（:focus-visible）视为「交互中」：鼠标点击画面会 focus 根节点，
        // 若把它也算交互，焦点一直留在根节点上会导致控制层播放中永远不自动隐藏。
        if (!controls) return
        const target = e.target as HTMLElement | null
        if (target?.matches(':focus-visible')) {
          interactingRef.current = true
          setUiVisible(true)
        }
      }}
      onBlur={(e) => {
        if (controls && !e.currentTarget.contains(e.relatedTarget as Node | null)) {
          interactingRef.current = false
          scheduleHide(1200)
        }
      }}
    >
      <video
        ref={videoRef}
        className={`vp__video ${videoClassName ?? ''}`}
        src={src}
        poster={poster}
        autoPlay={autoPlay}
        loop={loop}
        muted={muted}
        preload={preload}
        playsInline
        onClick={(e) => {
          // 鼠标点击画面由根节点统一处理，避免重复触发
          e.stopPropagation()
        }}
        onLoadedMetadata={(e) => {
          const v = e.currentTarget
          setDuration(Number.isFinite(v.duration) ? v.duration : 0)
          v.playbackRate = rate
          updateBuffered()
        }}
        onDurationChange={(e) =>
          setDuration(Number.isFinite(e.currentTarget.duration) ? e.currentTarget.duration : 0)
        }
        onTimeUpdate={(e) => {
          // 兜底同步播放状态：个别浏览器/自动播放/缓冲恢复场景可能漏发 play 事件，
          // 但时间在走就说明视频确实在播放，避免中央大播放按钮残留。
          if (!e.currentTarget.paused && !e.currentTarget.ended) syncPlayState(true)
          if (!draggingRef.current) setCurrentTime(e.currentTarget.currentTime)
          updateBuffered()
        }}
        onProgress={updateBuffered}
        onPlay={() => {
          setFailed(false)
          syncPlayState(true)
        }}
        onPause={() => syncPlayState(false)}
        onWaiting={() => setWaiting(true)}
        onPlaying={() => {
          setWaiting(false)
          syncPlayState(true)
        }}
        onCanPlay={() => {
          setWaiting(false)
          setFailed(false)
        }}
        onStalled={() => setWaiting(true)}
        onEnded={() => {
          setWaiting(false)
          syncPlayState(false)
          onEndedRef.current?.()
        }}
        onError={() => {
          setFailed(true)
          setWaiting(false)
          syncPlayState(false)
        }}
        onVolumeChange={(e) => {
          const v = e.currentTarget
          setMutedState(v.muted)
          setVolume(v.volume)
          if (v.volume > 0) lastVolumeRef.current = v.volume
        }}
        onRateChange={(e) => setRate(e.currentTarget.playbackRate)}
      />

      {waiting && !failed && (
        <div className="vp__center vp__center--passive">
          <MediaLoader label="正在加载视频…" />
        </div>
      )}

      {failed && (
        <div className="media-overlay media-overlay--error" role="alert">
          <MediaErrorPanel
            icon="video"
            title="视频暂时无法播放"
            description="文件可能仍在转码，或网络连接不稳定"
            onRetry={() => {
              const v = videoRef.current
              if (!v) return
              setFailed(false)
              setWaiting(true)
              v.load()
              void v.play().catch(() => {})
            }}
          />
        </div>
      )}

      {controls && !failed && (
        <div
          className="vp__overlay"
          onPointerEnter={(e) => {
            if (e.pointerType !== 'mouse') return
            interactingRef.current = true
            setUiVisible(true)
          }}
          onPointerLeave={(e) => {
            if (e.pointerType !== 'mouse') return
            interactingRef.current = false
            if (!dragging) scheduleHide(1200)
          }}
        >
          {!playing && !waiting && !failed && (
            <div className="vp__center">
              <button
                type="button"
                className="vp__big-play"
                onClick={togglePlay}
                aria-label="播放"
                title="播放（空格）"
              >
                <svg
                  viewBox="0 0 24 24"
                  width="28"
                  height="28"
                  fill="currentColor"
                  aria-hidden="true"
                >
                  <path d="M8 5.5v13l11-6.5z" />
                </svg>
              </button>
            </div>
          )}

          {seekHint && (
            <div key={seekHint.key} className="vp__seek-hint" aria-hidden="true">
              {seekHint.dir === 'back'
                ? `« 快退 ${DOUBLE_TAP_SEEK} 秒`
                : `快进 ${DOUBLE_TAP_SEEK} 秒 »`}
            </div>
          )}

          <div className="vp__controls">
            <div
              ref={progressRef}
              className={`vp__progress-row ${dragging ? 'is-dragging' : ''}`}
              role="slider"
              tabIndex={0}
              aria-label="播放进度"
              aria-valuemin={0}
              aria-valuemax={Math.round(duration)}
              aria-valuenow={Math.round(displayTime)}
              onPointerDown={onProgressDown}
              onPointerMove={onProgressMove}
              onPointerUp={(e) => finishProgress(e, true)}
              onPointerCancel={(e) => finishProgress(e, false)}
              onPointerLeave={() => {
                if (!draggingRef.current) setHoverTime(null)
              }}
            >
              <div className="vp__track">
                <div className="vp__buffered" style={{ width: `${bufferedRatio * 100}%` }} />
                <div className="vp__played" style={{ width: `${progressRatio * 100}%` }} />
                <div className="vp__thumb" style={{ left: `${progressRatio * 100}%` }} />
              </div>
              {(previewRatio !== null || dragging) && (
                <div
                  className="vp__tip"
                  style={{ left: `${(previewRatio ?? progressRatio) * 100}%` }}
                >
                  {formatTime(hoverTime ?? displayTime)}
                </div>
              )}
            </div>

            <div className="vp__buttons">
              <button
                type="button"
                className="vp__btn"
                onClick={togglePlay}
                aria-label={playing ? '暂停' : '播放'}
                title={playing ? '暂停（空格）' : '播放（空格）'}
              >
                {playing ? (
                  <svg
                    viewBox="0 0 24 24"
                    width="20"
                    height="20"
                    fill="currentColor"
                    aria-hidden="true"
                  >
                    <rect x="6.5" y="5" width="4" height="14" rx="1" />
                    <rect x="13.5" y="5" width="4" height="14" rx="1" />
                  </svg>
                ) : (
                  <svg
                    viewBox="0 0 24 24"
                    width="20"
                    height="20"
                    fill="currentColor"
                    aria-hidden="true"
                  >
                    <path d="M8 5.5v13l11-6.5z" />
                  </svg>
                )}
              </button>

              <span className="vp__time" aria-hidden="true">
                {formatTime(displayTime)} / {formatTime(duration)}
              </span>

              <span className="vp__spacer" />

              <button
                type="button"
                className="vp__btn vp__speed"
                onClick={cycleSpeed}
                aria-label={`播放速度 ${rate}x`}
                title="播放速度"
              >
                {rate === 1 ? '1×' : `${rate}×`}
              </button>

              {!ios && (
                <div className="vp__volume">
                  <button
                    type="button"
                    className="vp__btn"
                    onClick={toggleMute}
                    aria-label={mutedState || volume === 0 ? '取消静音' : '静音'}
                    title={mutedState || volume === 0 ? '取消静音（M）' : '静音（M）'}
                  >
                    {mutedState || volume === 0 ? (
                      <svg
                        viewBox="0 0 24 24"
                        width="20"
                        height="20"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        aria-hidden="true"
                      >
                        <path d="M4 9v6h4l5 4V5L8 9H4z" fill="currentColor" stroke="none" />
                        <path d="M17 9l4 6M21 9l-4 6" />
                      </svg>
                    ) : (
                      <svg
                        viewBox="0 0 24 24"
                        width="20"
                        height="20"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        aria-hidden="true"
                      >
                        <path d="M4 9v6h4l5 4V5L8 9H4z" fill="currentColor" stroke="none" />
                        <path d="M16.5 8.5a5 5 0 010 7M19 6a8.5 8.5 0 010 12" />
                      </svg>
                    )}
                  </button>
                  <input
                    className="vp__volume-slider"
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={mutedState ? 0 : volume}
                    aria-label="音量"
                    onChange={(e) => changeVolume(Number(e.target.value))}
                    onPointerDown={(e) => e.stopPropagation()}
                    style={{ ['--vp-vol' as string]: `${(mutedState ? 0 : volume) * 100}%` }}
                  />
                </div>
              )}

              {PIP_SUPPORTED && (
                <button
                  type="button"
                  className={`vp__btn ${pipActive ? 'is-active' : ''}`}
                  onClick={() => void togglePip()}
                  aria-label="画中画"
                  title="画中画（P）"
                >
                  <svg
                    viewBox="0 0 24 24"
                    width="20"
                    height="20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.8"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    aria-hidden="true"
                  >
                    <rect x="3" y="5" width="18" height="14" rx="2" />
                    <rect
                      x="12"
                      y="11"
                      width="7"
                      height="5"
                      rx="1"
                      fill="currentColor"
                      stroke="none"
                    />
                  </svg>
                </button>
              )}

              <button
                type="button"
                className="vp__btn"
                onClick={toggleFullscreen}
                aria-label={fullscreen ? '退出全屏' : '全屏横屏观看'}
                title={fullscreen ? '退出全屏（F）' : '全屏横屏观看（F）'}
              >
                {fullscreen ? (
                  <svg
                    viewBox="0 0 24 24"
                    width="20"
                    height="20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.8"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    aria-hidden="true"
                  >
                    <path d="M9 9H4V4M15 9h5V4M9 15H4v5M15 15h5v5" />
                  </svg>
                ) : (
                  <svg
                    viewBox="0 0 24 24"
                    width="20"
                    height="20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.8"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    aria-hidden="true"
                  >
                    <path d="M9 3H3v6M15 3h6v6M9 21H3v-6M15 21h6v-6" />
                  </svg>
                )}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
