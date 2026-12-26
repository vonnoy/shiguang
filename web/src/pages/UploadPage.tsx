import '../styles/upload-orbit.css'
import { ImagePlus, Images, ShieldCheck, Sparkles, Upload, X } from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { uploadApi } from '../api/upload'
import { BackButton } from '../components/IconButtons'
import { buildUploadItems, formatBytes, type UploadItem, withExtension } from './upload/transfer'
import { UploadAuthGate } from './upload/UploadAuthGate'
import { UploadDropZone } from './upload/UploadDropZone'
import { useUploadQueueContext } from './upload/UploadQueueContext'
import { UploadSections } from './upload/UploadSections'

/**
 * 多端上传页 `/upload`。
 * 流程：选择文件/拖拽 → 进入 App 内“待上传”宫格（预览、移除、继续添加）→ 点“上传 N 项”开始 →
 * 上传中可最小化为悬浮进度胶囊 → 完成后展示结果与失败项。
 */
export function UploadPage() {
  const navigate = useNavigate()
  const isCoarse = useMemo(() => {
    if (typeof window === 'undefined') return false
    return window.matchMedia('(pointer: coarse)').matches || navigator.maxTouchPoints > 0
  }, [])
  const isIOS = useMemo(() => {
    if (typeof navigator === 'undefined') return false
    const ua = navigator.userAgent
    return /iPhone|iPad|iPod/i.test(ua) || (/Macintosh/i.test(ua) && navigator.maxTouchPoints > 1)
  }, [])
  const [dragOver, setDragOver] = useState(false)
  const [pickerWaiting, setPickerWaiting] = useState<'idle' | 'waiting' | 'timeout'>('idle')
  const [auth, setAuth] = useState({
    checked: false,
    required: false,
    authenticated: true,
  })
  const [pwInput, setPwInput] = useState('')
  const [authError, setAuthError] = useState<string | null>(null)
  const [authBusy, setAuthBusy] = useState(false)
  const [staged, setStaged] = useState<UploadItem[]>([])
  const [minimized, setMinimized] = useState(false)

  const dropRef = useRef<HTMLElement>(null)
  const folderInputRef = useRef<HTMLInputElement>(null)
  const pickerRef = useRef<{ input: HTMLInputElement; handled: boolean } | null>(null)
  const pickerTimerRef = useRef<number | null>(null)
  const stagedPreviewsRef = useRef<string[]>([])

  const queue = useUploadQueueContext()
  const { phase, busy, beginUpload, reset, authExpired, clearAuthExpired } = queue

  // 上传过程中会话失效（401）：回到口令验证界面
  useEffect(() => {
    if (!authExpired) return
    setAuth((a) => ({ ...a, authenticated: false }))
    clearAuthExpired()
  }, [authExpired, clearAuthExpired])

  useEffect(() => {
    uploadApi
      .session()
      .then((s) => setAuth({ checked: true, ...s }))
      .catch((e: unknown) => {
        setAuth({ checked: true, required: false, authenticated: true })
        setAuthError(e instanceof Error ? e.message : String(e))
      })
  }, [])

  const loginUpload = async () => {
    if (!pwInput) return
    setAuthBusy(true)
    setAuthError(null)
    try {
      await uploadApi.login(pwInput)
      setAuth((a) => ({ ...a, authenticated: true }))
      setPwInput('')
    } catch (e) {
      setAuthError(e instanceof Error ? e.message : String(e))
    } finally {
      setAuthBusy(false)
    }
  }

  const clearStagedPreviews = useCallback(() => {
    for (const url of stagedPreviewsRef.current) URL.revokeObjectURL(url)
    stagedPreviewsRef.current = []
  }, [])

  useEffect(() => {
    const el = folderInputRef.current
    if (el) {
      el.setAttribute('webkitdirectory', '')
      el.setAttribute('directory', '')
    }
    return () => {
      if (pickerTimerRef.current !== null) window.clearTimeout(pickerTimerRef.current)
      window.dispatchEvent(new Event('shiguang:weather-resume'))
    }
  }, [])

  useEffect(() => {
    return () => clearStagedPreviews()
  }, [clearStagedPreviews])

  const handleFiles = useCallback((list: FileList | File[] | null | undefined) => {
    if (!list) return
    const files = Array.isArray(list) ? list : Array.from(list)
    if (files.length === 0) return
    const { items: built, previews } = buildUploadItems(files)
    stagedPreviewsRef.current.push(...previews)
    setStaged((prev) => [...prev, ...built])
  }, [])

  const removeStaged = (id: string) => {
    setStaged((prev) => {
      const target = prev.find((x) => x.id === id)
      if (target?.previewUrl) {
        URL.revokeObjectURL(target.previewUrl)
        stagedPreviewsRef.current = stagedPreviewsRef.current.filter((u) => u !== target.previewUrl)
      }
      return prev.filter((x) => x.id !== id)
    })
  }

  const startUpload = () => {
    const files = staged.filter((s) => s.status === 'pending').map((s) => s.file)
    if (files.length === 0) return
    clearStagedPreviews()
    setStaged([])
    setMinimized(false)
    void beginUpload(files)
  }

  // iOS Safari 上：隐藏 input、React 合成事件或 change 延迟都可能让相册选完「对勾/添加」后没反应。
  // 现在 input 透明覆盖在按钮上，事件用原生 addEventListener 绑定；这里同步取走 File 列表，
  // 由定时检查 / 窗口聚焦兜底读取；选择器打开期间暂停天气动画释放主线程。
  const processPickerInput = useCallback(
    (input: HTMLInputElement, retries = 4) => {
      const attempt = (left: number) => {
        const session = pickerRef.current
        if (session && session.handled) return
        const list = input.files
        if (list && list.length > 0) {
          if (session && session.input === input) session.handled = true
          else pickerRef.current = { input, handled: true }
          if (pickerTimerRef.current !== null) {
            window.clearTimeout(pickerTimerRef.current)
            pickerTimerRef.current = null
          }
          setPickerWaiting('idle')
          const picked = Array.from(list).map(withExtension)
          if (picked.length > 0) handleFiles(picked)
          // 注意：这里不要清空 input.value。iOS Safari 的 File 仍绑定在选择结果上，
          // 上传大文件期间提前清空会让文件引用失效（变成 0 字节/上传中断）；
          // 改为下一次打开选择器前再清空（startPicker）。
          window.dispatchEvent(new Event('shiguang:weather-resume'))
          return
        }
        if (left > 0) window.setTimeout(() => attempt(left - 1), 150)
      }
      attempt(retries)
    },
    [handleFiles],
  )

  const onPickerChange = useCallback(
    (input: HTMLInputElement) => {
      if (!pickerRef.current || pickerRef.current.input !== input) {
        pickerRef.current = { input, handled: false }
      }
      processPickerInput(input)
    },
    [processPickerInput],
  )

  const startPicker = useCallback(
    (input: HTMLInputElement) => {
      if (busy || input.disabled) return
      // 打开前清空，保证重选同一个文件也能触发 change；同时不破坏正在上传的旧 File 引用
      try {
        input.value = ''
      } catch {
        // ignore
      }
      setPickerWaiting('waiting')
      window.dispatchEvent(new Event('shiguang:weather-pause'))
      pickerRef.current = { input, handled: false }
      if (pickerTimerRef.current !== null) window.clearTimeout(pickerTimerRef.current)
      // 兜底轮询最长 180 秒：iOS 相册导出多个视频 / HEIC、或从 iCloud 下载原片可能比较久
      let left = 600
      const tick = () => {
        pickerTimerRef.current = null
        const s = pickerRef.current
        if (!s || s.handled || s.input !== input) return
        if (input.files && input.files.length > 0) {
          processPickerInput(input)
          return
        }
        left -= 1
        if (left > 0) {
          pickerTimerRef.current = window.setTimeout(tick, 300)
        } else {
          setPickerWaiting('timeout')
          window.dispatchEvent(new Event('shiguang:weather-resume'))
        }
      }
      pickerTimerRef.current = window.setTimeout(tick, 400)
    },
    [busy, processPickerInput],
  )

  // 用原生 DOM 事件绑定 input，不依赖 React 合成事件（部分 iOS Safari 上 file input 的合成事件不可靠）
  useEffect(() => {
    const root = dropRef.current
    if (!root) return
    const inputs = Array.from(root.querySelectorAll<HTMLInputElement>('input.upload-file-input'))
    const handleOpen = (e: Event) => startPicker(e.currentTarget as HTMLInputElement)
    const handleFilesEvent = (e: Event) => onPickerChange(e.currentTarget as HTMLInputElement)
    for (const input of inputs) {
      input.addEventListener('pointerdown', handleOpen)
      input.addEventListener('click', handleOpen)
      input.addEventListener('change', handleFilesEvent)
      input.addEventListener('input', handleFilesEvent)
    }
    return () => {
      for (const input of inputs) {
        input.removeEventListener('pointerdown', handleOpen)
        input.removeEventListener('click', handleOpen)
        input.removeEventListener('change', handleFilesEvent)
        input.removeEventListener('input', handleFilesEvent)
      }
    }
  }, [phase, staged.length, isCoarse, isIOS, startPicker, onPickerChange, auth.authenticated])

  useEffect(() => {
    const wake = () => {
      if (document.hidden) return
      const s = pickerRef.current
      if (s && !s.handled) processPickerInput(s.input, 10)
      // 用户取消选择时也尽快恢复天气动画（轮询仍会继续等待延迟到达的文件）
      window.setTimeout(() => {
        const cur = pickerRef.current
        if (!cur || cur.handled || !cur.input.files || cur.input.files.length === 0) {
          window.dispatchEvent(new Event('shiguang:weather-resume'))
          setPickerWaiting((w) => (w === 'waiting' ? 'idle' : w))
        }
      }, 1800)
    }
    window.addEventListener('focus', wake)
    window.addEventListener('pageshow', wake)
    document.addEventListener('visibilitychange', wake)
    return () => {
      window.removeEventListener('focus', wake)
      window.removeEventListener('pageshow', wake)
      document.removeEventListener('visibilitychange', wake)
    }
  }, [processPickerInput])

  const resetAll = () => {
    reset()
    clearStagedPreviews()
    setStaged([])
    setMinimized(false)
    setPickerWaiting('idle')
  }

  const pendingStaged = staged.filter((s) => s.status === 'pending').length
  const stagedBytes = staged
    .filter((s) => s.status === 'pending')
    .reduce((sum, s) => sum + s.file.size, 0)
  const inProgress = phase === 'uploading' || phase === 'scanning'

  return (
    <div className="timeline upload-shell">
      <header className="topbar topbar--upload">
        <BackButton onClick={() => navigate(-1)} />
        <div className="topbar__spacer" />
        <span className="topbar__title">上传</span>
      </header>

      <div className="timeline__scroll upload-scroll">
        <div className="upload-page">
          <header className="upload-head">
            <span className="upload-eyebrow">
              <Sparkles size={13} strokeWidth={2} aria-hidden="true" />
              原画质上传
            </span>
            <h1 className="upload-title">添加照片和视频</h1>
            <p className="upload-sub">
              从手机相册、电脑或硬盘里选，也可以直接拖进来。按原文件保存、不做压缩，上传完成后自动整理入库。
            </p>
          </header>

          {auth.checked && auth.required && !auth.authenticated && (
            <UploadAuthGate
              authBusy={authBusy}
              pwInput={pwInput}
              authError={authError}
              onPwInput={setPwInput}
              onLogin={() => void loginUpload()}
            />
          )}

          {auth.authenticated && phase === 'idle' && (
            <div className="upload-layout">
              {staged.length === 0 && (
                <UploadDropZone
                  isIOS={isIOS}
                  isCoarse={isCoarse}
                  busy={busy}
                  dragOver={dragOver}
                  pickerWaiting={pickerWaiting}
                  dropRef={dropRef}
                  folderInputRef={folderInputRef}
                  onSetDragOver={setDragOver}
                  onFiles={handleFiles}
                />
              )}

              {staged.length > 0 && (
                <section className="upload-staging glass" aria-label="待上传文件">
                  <div className="upload-staging__head">
                    <div className="upload-staging__head-main">
                      <span className="upload-staging__badge" aria-hidden="true">
                        <Images size={17} strokeWidth={1.9} />
                      </span>
                      <div>
                        <div className="upload-staging__title">
                          待上传 <b>{pendingStaged}</b> 项
                        </div>
                        <div className="upload-staging__sub">
                          {formatBytes(stagedBytes)}
                          {staged.length > pendingStaged
                            ? ` · ${staged.length - pendingStaged} 项已跳过`
                            : ' · 检查一下，可以继续添加或移除'}
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="btn btn--small"
                      onClick={() => {
                        clearStagedPreviews()
                        setStaged([])
                      }}
                    >
                      清空
                    </button>
                  </div>
                  <div className="upload-staging__grid">
                    {staged.map((it) => (
                      <div
                        key={it.id}
                        className={`staged-tile ${it.status === 'error' ? 'is-error' : ''}`}
                        title={it.error || it.file.name}
                      >
                        {it.previewUrl ? (
                          <img src={it.previewUrl} alt="" draggable={false} />
                        ) : (
                          <span className="staged-tile__fallback">
                            {it.file.name.split('.').pop()?.slice(0, 4).toUpperCase() || 'FILE'}
                          </span>
                        )}
                        <span className="staged-tile__name">
                          {it.error ? it.error : it.file.name}
                        </span>
                        <button
                          type="button"
                          className="staged-tile__remove"
                          onClick={() => removeStaged(it.id)}
                          aria-label={`移除 ${it.file.name}`}
                        >
                          <X size={13} strokeWidth={2.5} />
                        </button>
                      </div>
                    ))}
                    <label className="staged-tile staged-tile--add" title="继续添加">
                      <span className="staged-tile__add-icon">
                        <ImagePlus size={22} strokeWidth={1.7} />
                      </span>
                      <span className="staged-tile__name">继续添加</span>
                      <input
                        className="staged-tile__input"
                        type="file"
                        accept={isIOS ? undefined : 'image/*,video/*'}
                        multiple
                        // 打开选择器前再清空旧值（保证重选同一文件仍触发 change）；
                        // 不在 onChange 里立即清空，避免 iOS Safari 让 File 引用失效导致上传中断
                        onClick={(e) => {
                          e.currentTarget.value = ''
                        }}
                        onChange={(e) => {
                          handleFiles(e.target.files)
                        }}
                      />
                    </label>
                  </div>
                  <div className="upload-staging__footer">
                    <span className="upload-staging__hint">
                      <ShieldCheck size={14} strokeWidth={1.9} aria-hidden="true" />
                      按原文件保存，不压缩 · 上传中可最小化到后台
                    </span>
                    <button
                      type="button"
                      className="btn btn--primary upload-staging__submit"
                      onClick={startUpload}
                      disabled={pendingStaged === 0}
                    >
                      <Upload size={17} strokeWidth={2.2} />
                      上传 {pendingStaged} 项
                    </button>
                  </div>
                </section>
              )}
            </div>
          )}

          {inProgress && minimized ? (
            <section className="upload-collapsed glass" role="status" aria-label="上传进度">
              <span className="upload-pill__spinner" aria-hidden="true" />
              <div className="upload-collapsed__info">
                <div className="upload-collapsed__title">
                  {phase === 'scanning'
                    ? '正在整理照片与视频…'
                    : `正在上传 ${queue.percent}% · ${queue.doneCount + queue.errorCount}/${queue.items.length}`}
                </div>
                <div className="upload-progress">
                  <div
                    className={`upload-progress__bar ${phase === 'scanning' && !queue.scan?.total ? 'is-indeterminate' : ''}`}
                    style={{
                      width:
                        phase === 'scanning'
                          ? queue.scan?.total
                            ? `${queue.scanPercent}%`
                            : undefined
                          : `${queue.percent}%`,
                    }}
                  />
                </div>
              </div>
              <button type="button" className="btn btn--small" onClick={() => setMinimized(false)}>
                展开
              </button>
            </section>
          ) : (
            auth.authenticated && (
              <UploadSections
                phase={phase}
                scan={queue.scan}
                summary={queue.summary}
                items={queue.items}
                doneCount={queue.doneCount}
                errorCount={queue.errorCount}
                scanPercent={queue.scanPercent}
                loadedBytes={queue.loadedBytes}
                totalBytes={queue.totalBytes}
                percent={queue.percent}
                onAbort={queue.abort}
                onReset={resetAll}
                onGoHome={() => navigate('/')}
                onMinimize={() => setMinimized(true)}
                onRetryFailed={queue.retryFailed}
              />
            )
          )}
        </div>
      </div>
    </div>
  )
}
