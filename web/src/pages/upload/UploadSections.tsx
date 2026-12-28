// 上传页的状态区：
//   - UploadSections：扫描进度条 / 完成结果卡片 / 上传队列（环形进度 + 逐项列表）/ 失败项卡片；
//   - UploadItemRow（本文件内部复用）：单条上传项的渲染，队列和失败列表共用，避免两份 JSX 漂移。
//
// 口令卡片在 ./UploadAuthGate.tsx，来源选择区在 ./UploadDropZone.tsx。
// 全部是「受控展示组件」：状态和动作由 UploadPage / useUploadQueue 传入。

import {
  AlertCircle,
  ArrowRight,
  Check,
  CheckCircle2,
  Clock3,
  Loader2,
  Minimize2,
  RotateCcw,
  Sparkles,
} from 'lucide-react'
import type { CSSProperties } from 'react'
import type { ScanStatus } from '../../api/types'
import { formatBytes } from '../../format'
import type { UploadItem, UploadSummary } from './transfer'

/** 这两类错误是本地预检直接跳过的文件，重试也不会成功，所以不显示「重试失败项」 */
const SKIPPED_ERRORS = new Set(['不支持的文件类型（已跳过）', '空文件（已跳过）'])

function canRetryItem(it: UploadItem): boolean {
  return it.status === 'error' && !SKIPPED_ERRORS.has(it.error ?? '')
}

/**
 * 单条上传项。
 * - variant="queue"：队列里，含「等待 / 上传中 xx% / 秒传·重复·完成 / 失败」徽标、服务端路径与进度条；
 * - variant="failed"：完成页的失败列表，只显示失败徽标和错误原因。
 */
function UploadItemRow({ item: it, variant }: { item: UploadItem; variant: 'queue' | 'failed' }) {
  // 没有预览图时用扩展名占位（取前 4 个字符大写，如 HEIC / MOV / JPEG）
  const ext = it.file.name.split('.').pop()?.slice(0, 4).toUpperCase() || 'FILE'
  const name = it.relPath || it.file.name
  return (
    <div className={`upload-item is-${it.status}`}>
      <div className="upload-item__thumb">
        {it.previewUrl ? (
          <img src={it.previewUrl} alt="" />
        ) : (
          <span className="upload-item__ext">{ext}</span>
        )}
      </div>
      <div className="upload-item__info">
        <div className="upload-item__row">
          <div className="upload-item__name" title={name}>
            {name}
          </div>
          {variant === 'queue' ? (
            <span className={`upload-item__pill is-${it.status}`}>
              {it.status === 'pending' && (
                <>
                  <Clock3 size={12} strokeWidth={2} aria-hidden="true" />
                  等待
                </>
              )}
              {it.status === 'uploading' && (
                <>
                  <Loader2 size={12} strokeWidth={2.2} className="upload-spin" aria-hidden="true" />
                  {Math.round(it.progress * 100)}%
                </>
              )}
              {it.status === 'done' && (
                <>
                  <CheckCircle2 size={12} strokeWidth={2.2} aria-hidden="true" />
                  {it.instant ? '秒传' : it.duplicate ? '重复' : '完成'}
                </>
              )}
              {it.status === 'error' && (
                <>
                  <AlertCircle size={12} strokeWidth={2.2} aria-hidden="true" />
                  失败
                </>
              )}
            </span>
          ) : (
            <span className="upload-item__pill is-error">
              <AlertCircle size={12} strokeWidth={2.2} aria-hidden="true" />
              失败
            </span>
          )}
        </div>
        <div className="upload-item__meta">
          <span className="upload-item__size">{formatBytes(it.file.size)}</span>
          {it.status === 'error' && it.error && (
            <span className="upload-item__error">{it.error}</span>
          )}
          {variant === 'queue' && it.status === 'done' && it.serverPath && (
            <span className="upload-item__ok">
              {it.instant
                ? `已秒传（内容相同，复用 ${it.serverPath}）`
                : it.duplicate
                  ? `重复内容，已复用 ${it.serverPath}`
                  : `已上传到 ${it.serverPath}`}
            </span>
          )}
        </div>
        {variant === 'queue' && it.status === 'uploading' && (
          <div className="upload-item__bar">
            <div style={{ width: `${Math.round(it.progress * 100)}%` }} />
          </div>
        )}
      </div>
    </div>
  )
}

interface SectionsProps {
  /** 当前阶段：idle 选文件 → uploading 上传中 → scanning 服务端整理中 → done 完成 */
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
  onRetryFailed?: () => void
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
  onRetryFailed,
}: SectionsProps) {
  const retryableError = items.some(canRetryItem)
  const pendingCount = items.filter((i) => i.status === 'pending').length
  const uploadingCount = items.filter((i) => i.status === 'uploading').length
  const failedItems = items.filter((i) => i.status === 'error')

  return (
    <>
      {/* 阶段 1：文件已传完，服务端正在扫描入库 / 生成缩略图 */}
      {phase === 'scanning' && (
        <section className="upload-status glass" role="status">
          <span className="upload-status__icon" aria-hidden="true">
            <Sparkles size={20} strokeWidth={1.8} />
          </span>
          <div className="upload-status__main">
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
          </div>
        </section>
      )}

      {/* 阶段 2：全部结束，展示成功 / 失败 / 重复 / 秒传统计 */}
      {phase === 'done' && summary && (
        <section
          className={`upload-done glass ${summary.ok === 0 ? 'is-failed' : ''}`}
          role="status"
        >
          <div
            className={`upload-done__badge ${summary.ok === 0 ? 'is-empty' : ''}`}
            aria-hidden="true"
          >
            {summary.ok > 0 ? (
              <Check size={22} strokeWidth={2.6} />
            ) : (
              <AlertCircle size={22} strokeWidth={2.2} />
            )}
          </div>
          <div className="upload-done__text">
            <h2 className="upload-done__title">
              {summary.ok > 0
                ? `已添加 ${summary.ok} 个${summary.failed > 0 ? `，${summary.failed} 个失败` : ''}`
                : '这次没有上传成功的文件'}
            </h2>
            <p className="upload-done__sub">
              {summary.ok > 0
                ? (summary.duplicates > 0
                    ? `其中 ${summary.duplicates} 个与已有内容重复，已秒传/复用，没有重复占用空间。`
                    : '') +
                  (summary.scanFailed > 0
                    ? ` 已入库，其中 ${summary.scanFailed} 个文件处理失败（可稍后在后台数据页查看）`
                    : ' 已经可以到回忆流里看到了。')
                : '看看下面的列表，确认文件格式或点「重试失败项」再试一次。'}
            </p>
          </div>
          <div className="upload-actions upload-actions--center upload-done__actions">
            {summary.ok > 0 && (
              <button type="button" className="btn btn--primary upload-btn" onClick={onGoHome}>
                去回忆流看看
                <ArrowRight size={16} strokeWidth={2} aria-hidden="true" />
              </button>
            )}
            {retryableError && onRetryFailed && (
              <button type="button" className="btn upload-btn" onClick={onRetryFailed}>
                <RotateCcw size={15} strokeWidth={2} aria-hidden="true" />
                重试失败项
              </button>
            )}
            <button type="button" className="btn upload-btn" onClick={onReset}>
              继续上传
            </button>
          </div>
        </section>
      )}

      {/* 阶段 3：上传进行中或刚结束——环形总进度 + 逐项列表 */}
      {items.length > 0 && phase !== 'done' && (
        <section className="upload-queue glass" aria-label="上传进度">
          <div className="upload-queue__hero">
            {/* CSS 变量 --p 让纯 CSS 画环形进度（conic-gradient 读这个变量） */}
            <div
              className="upload-queue__ring"
              style={{ '--p': percent } as CSSProperties}
              aria-hidden="true"
            >
              <span>
                {percent}
                <i>%</i>
              </span>
            </div>
            <div className="upload-queue__headline">
              <span className="upload-queue__eyebrow">
                {phase === 'uploading'
                  ? `正在上传 · 已完成 ${doneCount} / ${items.length}`
                  : `共 ${items.length} 个文件`}
              </span>
              <div className="upload-queue__title">
                {formatBytes(loadedBytes)} <i>/ {formatBytes(totalBytes)}</i>
              </div>
              <div className="upload-queue__meta">
                {errorCount > 0 ? `${errorCount} 项失败 · ` : ''}
                上传中 {uploadingCount} · 等待 {pendingCount} · 完成 {doneCount}
              </div>
            </div>
            <div className="upload-queue__actions">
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
                    <button
                      type="button"
                      className="btn btn--small upload-cancel-btn"
                      onClick={onAbort}
                    >
                      取消上传
                    </button>
                  )}
                </>
              )}
            </div>
          </div>
          <div className="upload-progress upload-progress--lg">
            <div className="upload-progress__bar" style={{ width: `${percent}%` }} />
          </div>
          {(phase === 'uploading' || phase === 'scanning') && (
            <p className="upload-queue__tip">
              上传时请保持手机屏幕常亮并停留在本页面：iPhone 锁屏或切到其他 App
              后系统会暂停网页上传，回到页面会自动续传。
            </p>
          )}
          <div className="upload-list">
            {items.map((it) => (
              <UploadItemRow key={it.id} item={it} variant="queue" />
            ))}
          </div>
        </section>
      )}

      {/* 阶段 4：完成但有失败项——单独的失败列表 + 重试入口 */}
      {phase === 'done' && failedItems.length > 0 && (
        <section className="upload-queue upload-queue--failed glass">
          <div className="upload-queue__failed-head">
            <span className="upload-queue__title">
              未上传的文件 <i>· {errorCount} 项</i>
            </span>
            {retryableError && onRetryFailed && (
              <button type="button" className="btn btn--small" onClick={onRetryFailed}>
                <RotateCcw size={13} strokeWidth={2} aria-hidden="true" />
                重试失败项
              </button>
            )}
          </div>
          <div className="upload-list">
            {failedItems.map((it) => (
              <UploadItemRow key={it.id} item={it} variant="failed" />
            ))}
          </div>
        </section>
      )}
    </>
  )
}
