import { Minimize2 } from 'lucide-react'
import { formatBytes, type UploadItem, type UploadSummary } from './transfer'
import type { ScanStatus } from '../../api/types'

export function UploadAuthGate({
  authBusy,
  pwInput,
  authError,
  onPwInput,
  onLogin,
}: {
  authBusy: boolean
  pwInput: string
  authError: string | null
  onPwInput: (v: string) => void
  onLogin: () => void
}) {
  return (
    <section className="upload-auth glass" role="region" aria-label="上传口令">
      <h2 className="upload-auth__title">需要上传口令</h2>
      <p className="upload-auth__hint">
        服务已开启上传保护，请输入口令。验证后本设备 12 小时内无需重复输入。
      </p>
      <form
        className="upload-auth__form"
        onSubmit={(e) => {
          e.preventDefault()
          onLogin()
        }}
      >
        <input
          type="password"
          value={pwInput}
          onChange={(e) => onPwInput(e.target.value)}
          placeholder="上传口令"
          autoFocus
          disabled={authBusy}
        />
        <button type="submit" className="btn btn--primary" disabled={authBusy || !pwInput}>
          {authBusy ? '验证中…' : '验证'}
        </button>
      </form>
      {authError && <p className="upload-auth__error">{authError}</p>}
    </section>
  )
}

interface DropZoneProps {
  isIOS: boolean
  isCoarse: boolean
  busy: boolean
  dragOver: boolean
  pickerWaiting: 'idle' | 'waiting' | 'timeout'
  dropRef: React.RefObject<HTMLElement | null>
  folderInputRef: React.RefObject<HTMLInputElement | null>
  onSetDragOver: (v: boolean) => void
  onFiles: (files: FileList | File[]) => void
}

export function UploadDropZone({
  isIOS,
  isCoarse,
  busy,
  dragOver,
  pickerWaiting,
  dropRef,
  folderInputRef,
  onSetDragOver,
  onFiles,
}: DropZoneProps) {
  return (
    <section
      ref={dropRef}
      className={`upload-drop glass ${dragOver ? 'is-dragover' : ''} ${busy ? 'is-busy' : ''}`}
      onDragOver={(e) => {
        e.preventDefault()
        if (!busy) onSetDragOver(true)
      }}
      onDragLeave={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
        onSetDragOver(false)
      }}
      onDrop={(e) => {
        e.preventDefault()
        onSetDragOver(false)
        if (busy) return
        onFiles(e.dataTransfer.files)
      }}
    >
      <div className="upload-drop__icon" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="34" height="34" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M12 16V5M12 5l-4.5 4.5M12 5l4.5 4.5" />
          <path d="M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3" />
        </svg>
      </div>
      <div className="upload-drop__title">把照片或视频拖到这里</div>
      <div className="upload-drop__hint">或者从下面选择来源 · 单个文件最大 4 GB</div>

      <div className="upload-actions">
        <label className={`btn btn--primary upload-btn ${busy ? 'is-disabled' : ''}`}>
          <span>选择照片和视频</span>
          <input
            className="upload-file-input"
            type="file"
            // iOS 上混合 accept（image/*,video/*）在部分系统版本会让相册选择器
            // 选完点「添加」没反应；不加 accept 时系统会先弹「照片图库 / 拍照或录像 / 选取文件」，
            // 选「照片图库」可一次多选照片和视频，最稳。
            accept={isIOS ? undefined : 'image/*,video/*'}
            multiple
            disabled={busy}
          />
        </label>
        <label className={`btn upload-btn ${busy ? 'is-disabled' : ''}`}>
          <span>选择整个文件夹</span>
          <input
            ref={folderInputRef}
            className="upload-file-input"
            type="file"
            multiple
            disabled={busy}
          />
        </label>
        {isCoarse && (
          <>
            <label className={`btn upload-btn ${busy ? 'is-disabled' : ''}`}>
              <span>拍照</span>
              <input
                className="upload-file-input"
                type="file"
                accept="image/*"
                capture="environment"
                disabled={busy}
              />
            </label>
            <label className={`btn upload-btn ${busy ? 'is-disabled' : ''}`}>
              <span>录像</span>
              <input
                className="upload-file-input"
                type="file"
                accept="video/*"
                // iOS Safari 的 capture="environment" 录像会返回 480×360 低画质视频；
                // 去掉 capture 后走系统「拍照或录像」菜单，由原生相机以原始画质录制。
                capture={isIOS ? undefined : 'environment'}
                multiple={isIOS ? true : undefined}
                disabled={busy}
              />
            </label>
          </>
        )}
      </div>
      {pickerWaiting !== 'idle' && (
        <div
          className={`upload-picker-status ${pickerWaiting === 'timeout' ? 'is-timeout' : ''}`}
          role="status"
        >
          {pickerWaiting === 'waiting'
            ? '已打开系统选择器：选好照片/视频后点「添加」。若点了暂时没反应，请稍等几秒（iPhone 会在后台转换 HEIC/视频）…'
            : '没有收到文件：可在 iPhone 相册选择器右上角「选项 → 格式」选「当前」再试，或用「拍照」「录像」/「文件」选取。'}
        </div>
      )}
      {isIOS && (
        <div className="upload-drop__hint upload-drop__hint--ios">
          iPhone：点「选择照片和视频」后在系统菜单选「照片图库」可多选；想保留原始 HEIC 或避免转换卡顿，可在相册选择器右上角「选项 → 格式」选「当前」。录像请点「录像」再选「拍照或录像」，保留原始画质。
        </div>
      )}
    </section>
  )
}

interface SectionsProps {
  phase: 'idle' | 'uploading' | 'scanning' | 'done'
  scan: ScanStatus | null
  summary: UploadSummary | null
  items: UploadItem[]
  doneCount: number
  errorCount: number
  scanPercent: number
  loadedBytes: number
  totalBytes: number
  percent: number
  onAbort: () => void
  onReset: () => void
  onGoHome: () => void
  onMinimize: () => void
}

export function UploadSections({
  phase,
  scan,
  summary,
  items,
  doneCount,
  errorCount,
  scanPercent,
  loadedBytes,
  totalBytes,
  percent,
  onAbort,
  onReset,
  onGoHome,
  onMinimize,
}: SectionsProps) {
  return (
    <>
      {phase === 'scanning' && (
        <section className="upload-status glass" role="status">
          <div className="upload-status__row">
            <span>文件已上传，正在整理缩略图和拍摄时间…</span>
            <span className="upload-status__num">
              {scan?.total ? `${scan.processed} / ${scan.total}` : '准备中…'}
            </span>
          </div>
          <div className="upload-progress">
            <div
              className={`upload-progress__bar ${scan?.total ? '' : 'is-indeterminate'}`}
              style={{ width: scan?.total ? `${scanPercent}%` : undefined }}
            />
          </div>
        </section>
      )}

      {phase === 'done' && summary && (
        <section className="upload-done glass" role="status">
          <div className={`upload-done__badge ${summary.ok === 0 ? 'is-empty' : ''}`} aria-hidden="true">
            {summary.ok > 0 ? '✓' : '!'}
          </div>
          <h2 className="upload-done__title">
            {summary.ok > 0
              ? `已添加 ${summary.ok} 个${summary.failed > 0 ? `，${summary.failed} 个失败` : ''}`
              : '这次没有上传成功的文件'}
          </h2>
          <p className="upload-done__sub">
            {summary.ok > 0
              ? (summary.duplicates > 0 ? `其中 ${summary.duplicates} 个与已有内容重复，已秒传/复用，没有重复占用空间。` : '') +
                (summary.scanFailed > 0
                  ? ` 已入库，其中 ${summary.scanFailed} 个文件处理失败（可稍后在后台数据页查看）`
                  : ' 已经可以到回忆流里看到了。')
              : '看看下面的列表，确认文件格式或重新选择一次。'}
          </p>
          <div className="upload-actions upload-actions--center">
            {summary.ok > 0 && (
              <button type="button" className="btn btn--primary upload-btn" onClick={onGoHome}>
                去回忆流看看
              </button>
            )}
            <button type="button" className="btn upload-btn" onClick={onReset}>
              继续上传
            </button>
          </div>
        </section>
      )}

      {items.length > 0 && phase !== 'done' && (
        <section className="upload-queue glass">
          <div className="upload-queue__head">
            <span className="upload-queue__title">
              {phase === 'uploading'
                ? `正在上传 ${doneCount + errorCount} / ${items.length}`
                : `共 ${items.length} 个文件`}
            </span>
            <span className="upload-queue__meta">
              {formatBytes(loadedBytes)} / {formatBytes(totalBytes)} · {percent}%
              {(phase === 'uploading' || phase === 'scanning') && (
                <>
                  <button
                    type="button"
                    className="icon-btn icon-btn--sm upload-minimize-btn"
                    onClick={onMinimize}
                    aria-label="最小化到后台"
                    title="最小化到后台继续上传"
                  >
                    <Minimize2 size={16} strokeWidth={2} />
                  </button>
                  {phase === 'uploading' && (
                    <button type="button" className="btn btn--small upload-cancel-btn" onClick={onAbort}>
                      取消上传
                    </button>
                  )}
                </>
              )}
            </span>
          </div>
          <div className="upload-progress">
            <div className="upload-progress__bar" style={{ width: `${percent}%` }} />
          </div>
          <div className="upload-list">
            {items.map((it) => (
              <div key={it.id} className={`upload-item is-${it.status}`}>
                <div className="upload-item__thumb">
                  {it.previewUrl ? (
                    <img src={it.previewUrl} alt="" />
                  ) : (
                    <span>{it.file.name.split('.').pop()?.slice(0, 4).toUpperCase() || 'FILE'}</span>
                  )}
                </div>
                <div className="upload-item__info">
                  <div className="upload-item__name" title={it.relPath || it.file.name}>
                    {it.relPath || it.file.name}
                  </div>
                  <div className="upload-item__meta">
                    {formatBytes(it.file.size)}
                    {it.status === 'error' && it.error && (
                      <span className="upload-item__error"> · {it.error}</span>
                    )}
                    {it.status === 'done' && it.serverPath && (
                      <span className="upload-item__ok">
                        {' · '}
                        {it.instant
                          ? `已秒传（内容相同，复用 ${it.serverPath}）`
                          : it.duplicate
                            ? `重复内容，已复用 ${it.serverPath}`
                            : `已上传到 ${it.serverPath}`}
                      </span>
                    )}
                  </div>
                  {it.status === 'uploading' && (
                    <div className="upload-item__bar">
                      <div style={{ width: `${Math.round(it.progress * 100)}%` }} />
                    </div>
                  )}
                </div>
                <div className="upload-item__state">
                  {it.status === 'pending' && '等待'}
                  {it.status === 'uploading' && `${Math.round(it.progress * 100)}%`}
                  {it.status === 'done' && (it.instant ? '秒传' : it.duplicate ? '重复' : '完成')}
                  {it.status === 'error' && '失败'}
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {phase === 'done' && items.some((i) => i.status === 'error') && (
        <section className="upload-queue glass">
          <div className="upload-queue__head">
            <span className="upload-queue__title">未上传的文件</span>
          </div>
          <div className="upload-list">
            {items
              .filter((i) => i.status === 'error')
              .map((it) => (
                <div key={it.id} className="upload-item is-error">
                  <div className="upload-item__thumb">
                    <span>{it.file.name.split('.').pop()?.slice(0, 4).toUpperCase() || 'FILE'}</span>
                  </div>
                  <div className="upload-item__info">
                    <div className="upload-item__name" title={it.relPath || it.file.name}>
                      {it.relPath || it.file.name}
                    </div>
                    <div className="upload-item__meta">
                      {formatBytes(it.file.size)}
                      <span className="upload-item__error"> · {it.error}</span>
                    </div>
                  </div>
                  <div className="upload-item__state">失败</div>
                </div>
              ))}
          </div>
        </section>
      )}
    </>
  )
}
