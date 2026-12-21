import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ApiError } from '../../api/client'
import { discoverApi } from '../../api/discover'
import { UploadError, uploadApi } from '../../api/upload'
import type { ScanStatus, UploadResponse } from '../../api/types'
import {
  CHUNK_THRESHOLD,
  MAX_HASH_BYTES,
  UPLOAD_CONCURRENCY,
  buildUploadItems,
  uploadChunkedWithRetry,
  uploadSmallWithRetry,
  type UploadItem,
  type UploadSummary,
} from './transfer'

const THROTTLE_MS = 120

/** 原生 WebCrypto SHA-256：仅在安全上下文且 ≤128MB 时预计算（与旧版一致，避免阻塞主线程拖慢上传） */
async function fastFileSha256(file: File): Promise<string | null> {
  try {
    if (!window.isSecureContext || !crypto?.subtle || file.size > MAX_HASH_BYTES) return null
    const buf = await file.arrayBuffer()
    const digest = await crypto.subtle.digest('SHA-256', buf)
    return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('')
  } catch {
    return null
  }
}

export interface UploadQueueOptions {
  /** 上传会话失效（401）时通知页面重新要求口令 */
  onAuthExpired: () => void
}

/** 上传队列状态机：并发上传、秒传预检查、进度节流、扫描等待与资源清理。 */
export function useUploadQueue({ onAuthExpired }: UploadQueueOptions) {
  const [items, setItems] = useState<UploadItem[]>([])
  const [phase, setPhase] = useState<'idle' | 'uploading' | 'scanning' | 'done'>('idle')
  const [scan, setScan] = useState<ScanStatus | null>(null)
  const [summary, setSummary] = useState<UploadSummary | null>(null)

  const previewsRef = useRef<string[]>([])
  const abortRef = useRef<AbortController | null>(null)
  const busyRef = useRef(false)
  const unmountedRef = useRef(false)
  const progressRef = useRef<Map<string, number>>(new Map())
  const progressTimerRef = useRef<number | null>(null)
  const onAuthExpiredRef = useRef(onAuthExpired)
  onAuthExpiredRef.current = onAuthExpired

  const flushProgress = useCallback(() => {
    progressTimerRef.current = null
    const pending = progressRef.current
    if (pending.size === 0) return
    const entries = Array.from(pending.entries())
    pending.clear()
    setItems((prev) =>
      prev.map((it) => {
        const p = entries.find(([id]) => id === it.id)
        return p ? { ...it, progress: p[1] } : it
      }),
    )
  }, [])

  const patch = useCallback((id: string, partial: Partial<UploadItem>) => {
    setItems((prev) => prev.map((it) => (it.id === id ? { ...it, ...partial } : it)))
  }, [])

  // 进度事件很密集：按 120ms 合并刷新，避免每个 progress 事件都全量重渲染
  const patchProgress = useCallback(
    (id: string, progress: number) => {
      progressRef.current.set(id, progress)
      if (progressTimerRef.current === null) {
        progressTimerRef.current = window.setTimeout(flushProgress, THROTTLE_MS)
      }
    },
    [flushProgress],
  )

  const clearProgressTimer = useCallback(() => {
    if (progressTimerRef.current !== null) {
      window.clearTimeout(progressTimerRef.current)
      progressTimerRef.current = null
    }
    progressRef.current.clear()
  }, [])

  const waitForScanEnd = useCallback(async (): Promise<ScanStatus | null> => {
    for (let i = 0; i < 2400; i++) {
      if (unmountedRef.current) return null
      try {
        const st = await discoverApi.scanStatus()
        if (unmountedRef.current) return null
        setScan(st)
        if (!st.running && st.started_at) return st
      } catch {
        // 轮询抖动继续
      }
      await new Promise((r) => window.setTimeout(r, 350))
    }
    return null
  }, [])

  const beginUpload = useCallback(
    async (files: File[]) => {
      if (busyRef.current || files.length === 0) return
      busyRef.current = true
      setSummary(null)
      setScan(null)

      const { items: batch, previews } = buildUploadItems(files)
      previewsRef.current.push(...previews)
      setItems(batch)
      setPhase('uploading')

      const queue = batch.filter((i) => i.status === 'pending')
      let index = 0
      let okCount = 0
      let duplicateCount = 0
      let failedCount = batch.length - queue.length
      let authExpired = false
      const batchAbort = new AbortController()
      abortRef.current = batchAbort

      const handleAuthError = (e: unknown) => {
        if ((e instanceof UploadError || e instanceof ApiError) && e.status === 401) {
          authExpired = true
          onAuthExpiredRef.current()
          return true
        }
        return false
      }

      const worker = async () => {
        for (;;) {
          const my = index++
          if (my >= queue.length) break
          const item = queue[my]
          if (authExpired) {
            failedCount += 1
            patch(item.id, { status: 'error', error: '需要上传口令，请重新验证' })
            continue
          }
          if (batchAbort.signal.aborted) {
            failedCount += 1
            patch(item.id, { status: 'error', error: '已取消' })
            continue
          }
          patch(item.id, { status: 'uploading', progress: 0, error: undefined })
          try {
            // 秒传预检查：分块流式计算 SHA-256（内存占用恒定），已有相同内容则不上传文件本体
            const hash = await fastFileSha256(item.file)
            if (hash) {
              try {
                const check = await uploadApi.check(hash)
                if (check.exists && check.file) {
                  okCount += 1
                  duplicateCount += 1
                  patch(item.id, {
                    status: 'done',
                    progress: 1,
                    serverPath: check.file.path,
                    duplicate: true,
                    instant: true,
                  })
                  continue
                }
              } catch (e) {
                if (handleAuthError(e)) throw e
                // 预检查失败不影响正常上传
              }
            }
            const onProgress = (loaded: number, total: number) => {
              patchProgress(item.id, total > 0 ? loaded / total : 0)
            }
            const res: UploadResponse =
              item.file.size > CHUNK_THRESHOLD
                ? await uploadChunkedWithRetry(
                    item.file,
                    item.relPath,
                    hash,
                    batchAbort.signal,
                    onProgress,
                  )
                : await uploadSmallWithRetry(
                    item.file,
                    item.relPath,
                    hash,
                    batchAbort.signal,
                    onProgress,
                  )
            if (res.uploaded.length > 0) {
              const up = res.uploaded[0]
              okCount += 1
              if (up.duplicate) duplicateCount += 1
              patch(item.id, {
                status: 'done',
                progress: 1,
                serverPath: up.path,
                duplicate: up.duplicate,
                instant: up.instant,
              })
            } else {
              failedCount += 1
              patch(item.id, {
                status: 'error',
                error: res.errors[0]?.error || '上传失败',
              })
            }
          } catch (e) {
            handleAuthError(e)
            failedCount += 1
            patch(item.id, {
              status: 'error',
              error: e instanceof Error ? e.message : String(e),
            })
          }
        }
      }
      await Promise.all(
        Array.from({ length: Math.min(UPLOAD_CONCURRENCY, queue.length || 1) }, () => worker()),
      )
      clearProgressTimer()
      abortRef.current = null

      if (okCount > 0) {
        setPhase('scanning')
        let finalScan: ScanStatus | null = null
        // 先等任何正在跑的扫描结束，再主动触发一次保证刚上传的文件都被扫到
        for (let attempt = 0; attempt < 4; attempt++) {
          if (unmountedRef.current) break
          try {
            const res = await discoverApi.scanTrigger()
            if (res.started) {
              finalScan = await waitForScanEnd()
              break
            }
            await waitForScanEnd()
          } catch {
            finalScan = await waitForScanEnd()
            break
          }
        }
        if (!unmountedRef.current) {
          setSummary({
            ok: okCount,
            failed: failedCount,
            added: finalScan?.added ?? 0,
            scanFailed: finalScan?.failed ?? 0,
            duplicates: duplicateCount,
          })
        }
      } else if (!unmountedRef.current) {
        setSummary({
          ok: 0,
          failed: failedCount,
          added: 0,
          scanFailed: 0,
          duplicates: duplicateCount,
        })
      }
      if (!unmountedRef.current) setPhase('done')
      busyRef.current = false
    },
    [clearProgressTimer, patch, patchProgress, waitForScanEnd],
  )

  const reset = useCallback(() => {
    abortRef.current?.abort()
    abortRef.current = null
    clearProgressTimer()
    for (const url of previewsRef.current) URL.revokeObjectURL(url)
    previewsRef.current = []
    busyRef.current = false
    setItems([])
    setPhase('idle')
    setScan(null)
    setSummary(null)
  }, [clearProgressTimer])

  useEffect(() => {
    unmountedRef.current = false
    return () => {
      unmountedRef.current = true
      abortRef.current?.abort()
      for (const url of previewsRef.current) URL.revokeObjectURL(url)
      previewsRef.current = []
      if (progressTimerRef.current !== null) window.clearTimeout(progressTimerRef.current)
    }
  }, [])

  const stats = useMemo(() => {
    const busy = phase === 'uploading' || phase === 'scanning'
    const totalBytes = items.reduce(
      (n, it) => n + (it.status === 'error' && it.progress === 0 ? 0 : it.file.size),
      0,
    )
    const loadedBytes = items.reduce((n, it) => {
      if (it.status === 'done') return n + it.file.size
      if (it.status === 'uploading') return n + it.file.size * it.progress
      return n
    }, 0)
    const percent = totalBytes > 0 ? Math.min(100, Math.round((loadedBytes / totalBytes) * 100)) : 0
    const doneCount = items.filter((i) => i.status === 'done').length
    const errorCount = items.filter((i) => i.status === 'error').length
    const scanPercent =
      scan && scan.total > 0 ? Math.min(100, Math.round((scan.processed / scan.total) * 100)) : 0
    return { busy, totalBytes, loadedBytes, percent, doneCount, errorCount, scanPercent }
  }, [items, phase, scan])

  return {
    items,
    phase,
    scan,
    summary,
    ...stats,
    beginUpload,
    reset,
    abort: () => abortRef.current?.abort(),
  }
}
