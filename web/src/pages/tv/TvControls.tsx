const ICON_PROPS = {
  viewBox: '0 0 24 24',
  width: 20,
  height: 20,
  fill: 'none' as const,
  stroke: 'currentColor',
  strokeWidth: 1.8,
  strokeLinecap: 'round' as const,
  strokeLinejoin: 'round' as const,
  'aria-hidden': true,
}

const SourceIcon = ({ id }: { id: string }) => {
  if (id === 'on_this_day')
    return (
      <svg {...ICON_PROPS}>
        <path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1" />
        <path d="M3 4.5v4h4" />
        <path d="M12 8v4.2l2.8 1.7" />
      </svg>
    )
  if (id === 'featured')
    return (
      <svg {...ICON_PROPS}>
        <path d="M12 3.2l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17.1 6.6 20l1-6.1L3.2 9.6l6.1-.9L12 3.2z" />
      </svg>
    )
  if (id === 'collections')
    return (
      <svg {...ICON_PROPS}>
        <path d="M12 4l9 5-9 5-9-5 9-5z" />
        <path d="M3 13.5l9 5 9-5" />
      </svg>
    )
  // auto：全部回忆
  return (
    <svg {...ICON_PROPS}>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.8" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.8" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.8" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.8" />
    </svg>
  )
}

const SOURCES: { id: string; label: string; key: string }[] = [
  { id: 'auto', label: '全部', key: '1' },
  { id: 'on_this_day', label: '那年今日', key: '2' },
  { id: 'featured', label: '精选', key: '3' },
  { id: 'collections', label: '合集', key: '4' },
]

interface Props {
  source: string
  onSource: (s: string) => void
  onPrev: () => void
  onNext: () => void
  paused: boolean
  onTogglePause: () => void
  muted: boolean
  onToggleMute: () => void
  onToggleFullscreen: () => void
  onExit: () => void
  /** 一起看房间是否已开启（按钮高亮 + 打开二维码面板） */
  roomActive: boolean
  /** 正在创建房间（禁用按钮防重复点击） */
  roomBusy?: boolean
  onToggleRoom: () => void
}

/** 电视模式底部控制栏：来源切换 + 上一张/暂停/下一张 + 静音/全屏/退出。 */
export function TvControls({
  source,
  onSource,
  onPrev,
  onNext,
  paused,
  onTogglePause,
  muted,
  onToggleMute,
  onToggleFullscreen,
  onExit,
  roomActive,
  roomBusy = false,
  onToggleRoom,
}: Props) {
  return (
    <div className="tv__controls glass" onClick={(e) => e.stopPropagation()}>
      <div className="tv__sources" role="group" aria-label="内容来源">
        {SOURCES.map((s) => (
          <button
            key={s.id}
            type="button"
            className={`tv__icon-btn ${source === s.id ? 'is-active' : ''}`}
            onClick={() => onSource(s.id)}
            aria-label={s.label}
            aria-pressed={source === s.id}
            title={`${s.label}（${s.key}）`}
          >
            <SourceIcon id={s.id} />
            <span className="tv__tip" role="tooltip">
              {s.label}（{s.key}）
            </span>
          </button>
        ))}
      </div>
      <span className="tv__divider" aria-hidden="true" />
      <div className="tv__ops">
        <div className="tv__transport">
          <button
            type="button"
            className="tv__circle"
            onClick={onPrev}
            aria-label="上一张"
            title="上一张（←）"
          >
            <svg
              viewBox="0 0 24 24"
              width="22"
              height="22"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M15 5l-7 7 7 7" />
            </svg>
            <span className="tv__tip" role="tooltip">
              上一张（←）
            </span>
          </button>
          <button
            type="button"
            className="tv__circle tv__circle--main"
            onClick={onTogglePause}
            aria-label={paused ? '继续播放' : '暂停'}
            title={paused ? '继续播放（空格）' : '暂停（空格）'}
          >
            {paused ? (
              <svg
                viewBox="0 0 24 24"
                width="24"
                height="24"
                fill="currentColor"
                aria-hidden="true"
              >
                <path d="M8 5.2v13.6L19 12 8 5.2z" />
              </svg>
            ) : (
              <svg
                viewBox="0 0 24 24"
                width="22"
                height="22"
                fill="currentColor"
                aria-hidden="true"
              >
                <rect x="6.5" y="4.5" width="4" height="15" rx="1.2" />
                <rect x="13.5" y="4.5" width="4" height="15" rx="1.2" />
              </svg>
            )}
            <span className="tv__tip" role="tooltip">
              {paused ? '继续播放（空格）' : '暂停（空格）'}
            </span>
          </button>
          <button
            type="button"
            className="tv__circle"
            onClick={onNext}
            aria-label="下一张"
            title="下一张（→）"
          >
            <svg
              viewBox="0 0 24 24"
              width="22"
              height="22"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M9 5l7 7-7 7" />
            </svg>
            <span className="tv__tip" role="tooltip">
              下一张（→）
            </span>
          </button>
        </div>
        <span className="tv__divider" aria-hidden="true" />
        <button
          type="button"
          className={`tv__circle tv__circle--ghost ${roomActive ? 'is-active' : ''}`}
          onClick={onToggleRoom}
          disabled={roomBusy}
          aria-label={roomActive ? '一起看（显示二维码）' : '一起看（同步放映）'}
          title={roomActive ? '一起看 · 显示邀请二维码' : '一起看 · 生成房间二维码，手机扫码遥控'}
        >
          <svg
            viewBox="0 0 24 24"
            width="21"
            height="21"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <circle cx="9" cy="8" r="3" />
            <path d="M3.5 19c.6-3 2.8-4.5 5.5-4.5s4.9 1.5 5.5 4.5" />
            <path d="M16 5.5a2.7 2.7 0 0 1 0 5.2" />
            <path d="M17.5 14.6c1.9.5 3 1.9 3.4 4.1" />
          </svg>
          <span className="tv__tip" role="tooltip">
            一起看 · 手机扫码遥控
          </span>
        </button>
        <button
          type="button"
          className="tv__circle tv__circle--ghost"
          onClick={onToggleMute}
          aria-label={muted ? '取消静音' : '静音'}
          title={muted ? '取消静音（M）' : '静音（M）'}
        >
          {muted ? (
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
              <path d="M4 9.5h3.2L12 5.5v13l-4.8-4H4v-5z" />
              <path d="M16 9.5l5 5M21 9.5l-5 5" />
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
              <path d="M4 9.5h3.2L12 5.5v13l-4.8-4H4v-5z" />
              <path d="M15.5 9a4.4 4.4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11" />
            </svg>
          )}
          <span className="tv__tip" role="tooltip">
            {muted ? '取消静音（M）' : '静音（M）'}
          </span>
        </button>
        <button
          type="button"
          className="tv__circle tv__circle--ghost"
          onClick={onToggleFullscreen}
          aria-label="全屏"
          title="全屏（F）"
        >
          <svg
            viewBox="0 0 24 24"
            width="19"
            height="19"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
          </svg>
          <span className="tv__tip" role="tooltip">
            全屏（F）
          </span>
        </button>
        <button
          type="button"
          className="tv__circle tv__circle--ghost"
          onClick={onExit}
          aria-label="退出电视模式"
          title="退出（Esc）"
        >
          <svg
            viewBox="0 0 24 24"
            width="19"
            height="19"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
          <span className="tv__tip" role="tooltip">
            退出电视模式（Esc）
          </span>
        </button>
      </div>
    </div>
  )
}
