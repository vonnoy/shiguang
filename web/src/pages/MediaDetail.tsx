import { ChevronLeft, ChevronRight, Info, MessageCircle } from 'lucide-react'
import { motion } from 'motion/react'
import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { apiUrl } from '../api/client'
import { mediaApi } from '../api/media'
import type { MediaDetail, MediaItem, MediaNeighbors } from '../api/types'
import { AmbientBackdrop } from '../components/AmbientBackdrop'
import { useHide } from '../components/HideProvider'
import { BackButton } from '../components/IconButtons'
import { InteractionPanel } from '../components/InteractionPanel'
import { MediaErrorPanel, MediaLoader } from '../components/MediaState'
import { Sheet } from '../components/ui/Sheet'
import { VideoPlayer } from '../components/VideoPlayer'
import { ViewImage } from '../components/ViewImage'
import { useMediaQuery } from '../hooks/useMediaQuery'
import { useViewUrl } from '../hooks/useViewUrl'
import { MobileActionBar, ViewerInfoPanel } from './mediaDetail/parts'
import { usePhotoGestures } from './mediaDetail/usePhotoGestures'

function thumbStyle(thumbUrl: string | null | undefined) {
  return thumbUrl ? { backgroundImage: `url(${apiUrl(thumbUrl)})` } : undefined
}

/** 毛玻璃背景图：照片用原图（可直接显示时），视频/未就绪时用封面 */
function backdropSource(detail: MediaDetail | null): string | null {
  if (!detail) return null
  if (detail.thumb_url) return apiUrl(detail.thumb_url)
  if (detail.kind === 'photo' && detail.view_state === 'ready') return apiUrl(detail.view_url)
  return null
}

export function MediaDetailPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [detail, setDetail] = useState<MediaDetail | null>(null)
  const [neighbors, setNeighbors] = useState<MediaNeighbors | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [showLive, setShowLive] = useState(false)
  const [showSocial, setShowSocial] = useState(false)
  const [showInfo, setShowInfo] = useState(false)
  const [panelOpen, setPanelOpen] = useState(false)
  const [panelTab, setPanelTab] = useState<'info' | 'social'>('info')
  const [picked, setPicked] = useState<boolean | null>(null)
  const isDesktop = useMediaQuery('(min-width: 960px)')
  const { requestHide, hiddenIds } = useHide()
  const view = useViewUrl(detail)
  const liveView = useViewUrl(detail?.live_video ?? null)
  const photoInteractive =
    !!detail && detail.kind === 'photo' && !(showLive && detail.live_video) && view.ready
  const videoInteractive = !!detail && detail.kind === 'video'

  const goTo = (item: MediaItem | null | undefined) => {
    if (!item) return
    navigate(`/media/${item.id}`, { replace: true })
  }

  const {
    immersive,
    dragX,
    dragging,
    zoom,
    pan,
    panning,
    zoomBoxRef,
    resetGestures,
    resetZoom,
    zoomToPoint,
    onPointerDown,
    onPointerMove,
    finishPointer,
  } = usePhotoGestures({
    photoInteractive,
    videoInteractive,
    prev: neighbors?.prev ?? null,
    next: neighbors?.next ?? null,
    goTo,
  })

  // 在这张的详情页把它隐藏后，直接退回上一页
  useEffect(() => {
    if (detail && hiddenIds.has(detail.id)) navigate(-1)
  }, [detail, hiddenIds, navigate])

  useEffect(() => {
    let cancelled = false
    setDetail(null)
    setNeighbors(null)
    setError(null)
    setShowLive(false)
    setShowSocial(false)
    setShowInfo(false)
    setPicked(null)
    resetGestures()
    const onId = Number(id)
    mediaApi
      .detail(onId)
      .then((d) => {
        if (!cancelled) setDetail(d)
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    mediaApi
      .neighbors(onId)
      .then((n) => {
        if (!cancelled) setNeighbors(n)
      })
      .catch(() => {
        if (!cancelled) setNeighbors(null)
      })
    return () => {
      cancelled = true
    }
    // resetGestures 由内部 refs/状态组成，仅在切换媒体时调用
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id])

  useEffect(() => {
    resetGestures()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showLive])

  const socialVisible = showSocial || (isDesktop && panelOpen && panelTab === 'social')
  const infoVisible = showInfo || (isDesktop && panelOpen && panelTab === 'info')

  // 打开互动区域时查询是否已在家庭片单
  useEffect(() => {
    if (!socialVisible || !detail) return
    let alive = true
    import('../api/interactions')
      .then(({ interactionApi }) => interactionApi.picks())
      .then((picks) => {
        if (alive) setPicked(picks.some((p) => p.id === detail.id))
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [socialVisible, detail])

  const prev = neighbors?.prev ?? null
  const next = neighbors?.next ?? null

  // 键盘：← 上一张（更新）、→ 下一张（更旧）；Esc 关闭侧栏
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && panelOpen && isDesktop) {
        setPanelOpen(false)
        return
      }
      const t = e.target as HTMLElement | null
      if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return
      if (panelOpen || showSocial || showInfo) return
      if (e.key === 'ArrowLeft') {
        if (prev) {
          e.preventDefault()
          navigate(`/media/${prev.id}`, { replace: true })
        }
      } else if (e.key === 'ArrowRight') {
        if (next) {
          e.preventDefault()
          navigate(`/media/${next.id}`, { replace: true })
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [navigate, prev, next, panelOpen, isDesktop, showSocial, showInfo])

  // 预加载前后两张，切换时尽量无等待
  useEffect(() => {
    for (const item of [neighbors?.prev, neighbors?.next]) {
      if (!item) continue
      const url =
        item.kind === 'photo' && item.view_state === 'ready'
          ? apiUrl(item.view_url)
          : item.thumb_url
            ? apiUrl(item.thumb_url)
            : null
      if (url) {
        const img = new Image()
        img.src = url
      }
    }
  }, [neighbors])

  const openSocialPanel = () => {
    if (isDesktop) {
      setPanelTab('social')
      setPanelOpen(true)
    } else {
      setShowSocial(true)
    }
  }

  const openInfoPanel = () => {
    if (isDesktop) {
      setPanelTab('info')
      setPanelOpen((v) => (panelTab === 'info' ? !v : true))
    } else {
      setShowInfo(true)
    }
  }

  return (
    <div
      className={`viewer ${immersive ? 'is-immersive' : ''} ${zoom > 1 ? 'is-zoomed' : ''} ${panelOpen && isDesktop ? 'has-panel' : ''}`}
    >
      <AmbientBackdrop src={backdropSource(detail)} />
      <header className="topbar viewer__topbar">
        <BackButton onClick={() => navigate(-1)} />
        <div className="topbar__spacer" />
        {detail && (
          <button
            type="button"
            className="chip viewer__hide-btn"
            onClick={() => requestHide(detail)}
          >
            不再显示这张
          </button>
        )}
        {detail && isDesktop && (
          <button
            type="button"
            className={`icon-btn ${panelOpen && panelTab === 'info' ? 'is-active' : ''}`}
            onClick={openInfoPanel}
            aria-label="信息侧栏"
            title="照片信息与下载"
          >
            <Info size={19} strokeWidth={1.8} />
          </button>
        )}
        {detail && !isDesktop && (
          <button
            type="button"
            className="icon-btn"
            onClick={() => setShowInfo(true)}
            aria-label="照片信息"
          >
            <Info size={19} strokeWidth={1.8} />
          </button>
        )}
        {detail && (
          <button
            type="button"
            className={`icon-btn ${socialVisible ? 'is-active' : ''}`}
            onClick={() => {
              if (isDesktop) {
                if (panelOpen && panelTab === 'social') setPanelOpen(false)
                else openSocialPanel()
              } else setShowSocial(true)
            }}
            aria-label="评论与回应"
            title="评论与回应"
          >
            <MessageCircle size={19} strokeWidth={1.8} />
          </button>
        )}
      </header>

      <div
        className={`viewer__body ${zoom > 1 ? 'is-zoomed' : ''}`}
        onPointerDownCapture={onPointerDown}
        onPointerMoveCapture={onPointerMove}
        onPointerUpCapture={(e) => finishPointer(e, false)}
        onPointerCancelCapture={(e) => finishPointer(e, true)}
      >
        {neighbors?.prev && (
          <button
            type="button"
            className="viewer__nav viewer__nav--prev"
            onClick={() => goTo(neighbors.prev)}
            aria-label="上一张"
            title="上一张（←）"
          >
            <svg
              viewBox="0 0 24 24"
              width="24"
              height="24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M15 5l-7 7 7 7" />
            </svg>
          </button>
        )}
        {neighbors?.next && (
          <button
            type="button"
            className="viewer__nav viewer__nav--next"
            onClick={() => goTo(neighbors.next)}
            aria-label="下一张"
            title="下一张（→）"
          >
            <svg
              viewBox="0 0 24 24"
              width="24"
              height="24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M9 5l7 7-7 7" />
            </svg>
          </button>
        )}
        <div
          className={`viewer__stage ${dragging ? 'is-dragging' : ''}`}
          style={
            dragX !== 0
              ? {
                  transform: `translate3d(${dragX}px, 0, 0) scale(${(
                    1 - Math.min(Math.abs(dragX) / 2600, 0.04)
                  ).toFixed(4)})`,
                }
              : undefined
          }
        >
          {error && <div className="state state--error">加载失败：{error}</div>}
          {!detail && !error && <div className="state">加载中…</div>}
          {detail && (
            <motion.div
              key={detail.id}
              className="viewer__motion"
              initial={{ opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1 }}
              transition={{ type: 'spring', stiffness: 240, damping: 28 }}
            >
              {detail.kind === 'video' ? (
                view.failed ? (
                  <div
                    className="viewer__media viewer__pending"
                    style={thumbStyle(detail.thumb_url)}
                  >
                    <MediaErrorPanel
                      icon="video"
                      title="预览准备失败"
                      description={view.error}
                      onRetry={view.retry}
                    />
                  </div>
                ) : view.ready ? (
                  <VideoPlayer
                    className="viewer__video-wrap"
                    videoClassName="viewer__media"
                    src={view.url}
                    poster={detail.thumb_url ? apiUrl(detail.thumb_url) : undefined}
                    autoPlay
                    preload="auto"
                  />
                ) : (
                  <div
                    className="viewer__media viewer__pending"
                    style={thumbStyle(detail.thumb_url)}
                  >
                    <MediaLoader
                      label={
                        view.progress != null
                          ? `正在准备视频预览… ${view.progress}%`
                          : '正在准备视频预览…首次播放需要转码'
                      }
                    />
                  </div>
                )
              ) : showLive && detail.live_video ? (
                liveView.failed ? (
                  <div
                    className="viewer__media viewer__pending"
                    style={thumbStyle(detail.thumb_url)}
                  >
                    <MediaErrorPanel
                      icon="video"
                      title="实况视频准备失败"
                      description={liveView.error}
                      onRetry={liveView.retry}
                    />
                  </div>
                ) : liveView.ready ? (
                  <video
                    className="viewer__media"
                    autoPlay
                    loop
                    muted
                    playsInline
                    poster={detail.thumb_url ? apiUrl(detail.thumb_url) : undefined}
                    src={liveView.url}
                  />
                ) : (
                  <div
                    className="viewer__media viewer__pending"
                    style={thumbStyle(detail.thumb_url)}
                  >
                    <MediaLoader label="正在准备实况…" />
                  </div>
                )
              ) : (
                <div
                  ref={zoomBoxRef}
                  className={`viewer__zoom ${photoInteractive ? 'is-zoomable' : ''} ${
                    zoom > 1 ? 'is-zoomed' : ''
                  } ${panning ? 'is-panning' : ''}`}
                  style={
                    zoom > 1
                      ? { transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})` }
                      : undefined
                  }
                >
                  <ViewImage item={detail} className="viewer__media" alt="" />
                </div>
              )}
            </motion.div>
          )}
        </div>

        {detail && !isDesktop && (
          <MobileActionBar
            detail={detail}
            onOpenSocial={openSocialPanel}
            zoom={zoom}
            onToggleZoom={() =>
              zoom > 1 ? resetZoom() : zoomToPoint(window.innerWidth / 2, window.innerHeight / 2)
            }
            showLive={showLive}
            onToggleLive={() => setShowLive((v) => !v)}
            photoReady={view.ready}
            immersive={immersive}
          />
        )}

        {/* 视频：移动端改为左右滑动切换（滑动时两侧浮现方向提示），不再用悬浮按钮遮挡画面 */}
        {videoInteractive && (
          <div className="viewer__swipe-cues" aria-hidden="true">
            <span
              className={`viewer__swipe-cue viewer__swipe-cue--prev ${dragging && dragX > 16 ? 'is-active' : ''}`}
            >
              <ChevronLeft size={26} strokeWidth={2} />
            </span>
            <span
              className={`viewer__swipe-cue viewer__swipe-cue--next ${dragging && dragX < -16 ? 'is-active' : ''}`}
            >
              <ChevronRight size={26} strokeWidth={2} />
            </span>
          </div>
        )}
      </div>

      {/* 桌面端右侧可开合信息/互动侧栏 */}
      {isDesktop && detail && (
        <>
          {panelOpen && (
            <button
              type="button"
              className="viewer__panel-backdrop"
              aria-label="关闭侧栏"
              onClick={() => setPanelOpen(false)}
            />
          )}
          <aside
            className={`viewer__panel glass ${panelOpen ? 'is-open' : ''}`}
            aria-hidden={!panelOpen}
          >
            <div className="viewer__panel-head">
              <div className="segmented segmented--sm" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={panelTab === 'info'}
                  className={`segmented__item ${panelTab === 'info' ? 'is-active' : ''}`}
                  onClick={() => setPanelTab('info')}
                >
                  <Info size={15} strokeWidth={1.8} />
                  信息
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={panelTab === 'social'}
                  className={`segmented__item ${panelTab === 'social' ? 'is-active' : ''}`}
                  onClick={() => setPanelTab('social')}
                >
                  <MessageCircle size={15} strokeWidth={1.8} />
                  互动
                </button>
              </div>
              <button
                type="button"
                className="icon-btn icon-btn--sm"
                onClick={() => setPanelOpen(false)}
                aria-label="收起侧栏"
              >
                <svg
                  viewBox="0 0 24 24"
                  width="18"
                  height="18"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden="true"
                >
                  <path d="M9 6l6 6-6 6" />
                </svg>
              </button>
            </div>
            <div className="viewer__panel-body">
              {infoVisible && <ViewerInfoPanel detail={detail} />}
              {panelTab === 'social' && (
                <InteractionPanel
                  targetType="media"
                  targetId={detail.id}
                  showPick
                  picked={picked}
                  onPickChange={setPicked}
                  variant="inline"
                  showHeader={false}
                />
              )}
            </div>
          </aside>
        </>
      )}

      {/* 手机端信息 / 互动底部抽屉 */}
      {!isDesktop && (
        <>
          <Sheet
            open={showSocial}
            onClose={() => setShowSocial(false)}
            title="评论与回应"
            subtitle="这张回忆"
            className="social-sheet"
          >
            {detail && (
              <InteractionPanel
                targetType="media"
                targetId={detail.id}
                showPick
                picked={picked}
                onPickChange={setPicked}
                variant="inline"
                showHeader={false}
              />
            )}
          </Sheet>
          <Sheet
            open={showInfo}
            onClose={() => setShowInfo(false)}
            title="照片信息"
            subtitle={detail ? `${detail.width ?? '?'} × ${detail.height ?? '?'}` : undefined}
          >
            {detail && <ViewerInfoPanel detail={detail} />}
          </Sheet>
        </>
      )}
    </div>
  )
}
