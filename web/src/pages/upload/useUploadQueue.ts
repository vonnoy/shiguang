import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ApiError } from '../../api/client'
import { discoverApi } from '../../api/discover'
import { UploadError, uploadApi } from '../../api/upload'
import type { ScanStatus, UploadResponse } from '../../api/types'
import { sha256FileHex } from './sha256'
import {
  CHUNK_THRESHOLD,
  MAX_HASH_BYTES,
  UPLOAD_CONCURRENCY,
  buildUploadItems,
  uploadChunkedWithRetry,
  uploadSmallWithRetry,
  type ItemStatus,
  type UploadItem,
  type UploadSummary,
} from './transfer'

const THROTTLE_MS = 120
/** ≤ 该大小用 WebCrypto 原生哈希（快，但要整块读入内存）；更大的文件改流式 JS 哈希，内存恒定 */
const WEBCRYPTO_HASH_LIMIT = 24 * 1024 * 1024
/** 预检查哈希的最长等待：超时就跳过秒传预检查直接上传，不能把队列卡在本地计算上 */
const HASH_TIMEOUT_MS = 45_000
/** 建批次时就被判定不可上传的固定错误（重试没有意义） */
const SKIPPED_ERRORS = new Set(['不支持的文件类型（已跳过）', '空文件（已跳过）'])

/** Promise 超时兜底：到点返回 fallback（不会取消底层操作，只是不再等待它） */
function withTimeout<T>(promise: Promise<T>, ms: number, fallback: T): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<T>((resolve) => {
    timer = setTimeout(() => resolve(fallback), ms)
  })
  return Promise.race([promise, timeout]).finally(() => {
    if (timer !== undefined) clearTimeout(timer)
  })
}

/**
 * 计算文件 SHA-256（秒传预检查用）：
 * - ≤24MB 且安全上下文：WebCrypto 原生摘要（最快）
 * - 24MB ~ 128MB：分块流式 JS 哈希（sha256FileHex，每次只读 4MB，避免一次性把上百 MB 读进内存）
 * - >128MB 或失败：返回 null，跳过预检查直接上传（服务端仍会判重）
 */
async function computeFileHash(file: File): Promise<string | null> {
  try {
    if (file.size > MAX_HASH_BYTES) return null
    if (window.isSecureContext && crypto?.subtle && file.size <= WEBCRYPTO_HASH_LIMIT) {
      const buf = await file.arrayBuffer()
      const digest = await crypto.subtle.digest('SHA-256', buf)
      return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('')
    }
    return await sha256FileHex(file)
  } catch {
    return null
  }
}

export interface UploadQueueOptions {
  /** 上传会话失效（401）时通知页面重新要求口令 */
  onAuthExpired: () => void
}

/** 上传队列状态机：并发上传、秒传预检查、进度节流、停滞超时自动重试、扫描等待与资源清理。 */
export function useUploadQueue({ onAuthExpired }: UploadQueueOptions) {
  const [items, setItems] = useState<UploadItem[]>([])
  const [phase, setPhase] = useState<'idle' | 'uploading' | 'scanning' | 'done'>('idle')
  const [scan, setScan] = useState<ScanStatus | null>(null)
  const [summary, setSummary] = useState<UploadSummary | null>(null)

  const previewsRef = useRef<string[]>([])
  const abortRef = useRef<AbortController | null>(null)
  const busyRef = useRef(false)
  const unmountedRef = useRef(false)
  /** 每轮上传的代号：reset / 重新开始后，旧一轮的回调不再覆盖新状态 */
  const runSeqRef = useRef(0)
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
    let idlePolls = 0
    for (let i = 0; i < 2400; i++) {
      if (unmountedRef.current) return null
      try {
        const st = await discoverApi.scanStatus()
        if (unmountedRef.current) return null
        setScan(st)
        if (!st.running && st.started_at) return st
        // 服务端始终没有扫描记录（例如扫描接口被拒绝）：不要空等十几分钟
        if (!st.running && !st.started_at) {
          idlePolls += 1
          if (idlePolls >= 12) return null
        } else {
          idlePolls = 0
        }
      } catch {
        // 轮询抖动继续
      }
      await new Promise((r) => window.setTimeout(r, 350))
    }
    return null
  }, [])

  /**
   * 跑一轮上传队列：allItems 用于汇总最终成功 / 失败数，queue 是本轮真正要上传的条目。
   * beginUpload（首次批量）与 retryFailed（只重试失败项）共用。
   */
  const runQueue = useCallback(
    async (allItems: UploadItem[], queue: UploadItem[]) => {
      const runSeq = ++runSeqRef.current
      busyRef.current = true
      setSummary(null)
      setScan(null)
      setPhase('uploading')

      const statusById = new Map<string, ItemStatus>()
      const duplicateIds = new Set<string>()
      for (const it of allItems) {
        statusById.set(it.id, it.status)
        if (it.status === 'done' && it.duplicate) duplicateIds.add(it.id)
      }

      const batchAbort = new AbortController()
      abortRef.current = batchAbort
      let index = 0
      let authExpired = false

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
            statusById.set(item.id, 'error')
            patch(item.id, { status: 'error', error: '需要上传口令，请重新验证' })
            continue
          }
          if (batchAbort.signal.aborted) {
            statusById.set(item.id, 'error')
            patch(item.id, { status: 'error', error: '已取消' })
            continue
          }
          patch(item.id, { status: 'uploading', progress: 0, error: undefined })
          statusById.set(item.id, 'uploading')
          try {
            // 秒传预检查：计算内容哈希（带超时兜底），已有相同内容则不上传文件本体
            const hash = await withTimeout(computeFileHash(item.file), HASH_TIMEOUT_MS, null)
            if (hash) {
              try {
                const check = await uploadApi.check(hash)
                if (check.exists && check.file) {
                  statusById.set(item.id, 'done')
                  duplicateIds.add(item.id)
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
              statusById.set(item.id, 'done')
              if (up.duplicate) duplicateIds.add(item.id)
              patch(item.id, {
                status: 'done',
                progress: 1,
                serverPath: up.path,
                duplicate: up.duplicate,
                instant: up.instant,
              })
            } else {
              statusById.set(item.id, 'error')
              patch(item.id, {
                status: 'error',
                error: res.errors[0]?.error || '上传失败',
              })
            }
          } catch (e) {
            handleAuthError(e)
            statusById.set(item.id, 'error')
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
      if (abortRef.current === batchAbort) abortRef.current = null
      // reset() / 新一轮上传已开始：旧这一轮不再写结果
      if (unmountedRef.current || runSeqRef.current !== runSeq) {
        if (runSeqRef.current === runSeq) busyRef.current = false
        return
      }

      const okCount = Array.from(statusById.values()).filter((s) => s === 'done').length
      const failedCount = Array.from(statusById.values()).filter((s) => s === 'error').length
      const duplicateCount = duplicateIds.size

      if (okCount > 0) {
        setPhase('scanning')
        let finalScan: ScanStatus | null = null
        // 先等任何正在跑的扫描结束，再主动触发一次保证刚上传的文件都被扫到
        for (let attempt = 0; attempt < 4; attempt++) {
          if (unmountedRef.current || runSeqRef.current !== runSeq) break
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
        if (unmountedRef.current || runSeqRef.current !== runSeq) {
          if (runSeqRef.current === runSeq) busyRef.current = false
          return
        }
        setSummary({
          ok: okCount,
          failed: failedCount,
          added: finalScan?.added ?? 0,
          scanFailed: finalScan?.failed ?? 0,
          duplicates: duplicateCount,
        })
      } else {
        setSummary({
          ok: 0,
          failed: failedCount,
          added: 0,
          scanFailed: 0,
          duplicates: duplicateCount,
        })
      }
      setPhase('done')
      busyRef.current = false
    },
    [clearProgressTimer, patch, patchProgress, waitForScanEnd],
  )

  const beginUpload = useCallback(
    async (files: File[]) => {
      if (busyRef.current || files.length === 0) return
      const { items: batch, previews } = buildUploadItems(files)
      previewsRef.current.push(...previews)
      setItems(batch)
      const queue = batch.filter((i) => i.status === 'pending')
      await runQueue(batch, queue)
    },
    [runQueue],
  )

  /** 只重试失败的条目（已完成的保留；分片上传会从服务端已有偏移续传） */
  const retryFailed = useCallback(() => {
    if (busyRef.current) return
    const retryable = items.filter(
      (it) => it.status === 'error' && !SKIPPED_ERRORS.has(it.error ?? ''),
    )
    if (retryable.length === 0) return
    const retryIds = new Set(retryable.map((it) => it.id))
    const nextItems = items.map((it) =>
      retryIds.has(it.id)
        ? { ...it, status: 'pending' as const, progress: 0, error: undefined }
        : it,
    )
    setItems(nextItems)
    void runQueue(
      nextItems,
      nextItems.filter((it) => retryIds.has(it.id)),
    )
  }, [items, runQueue])

  const reset = useCallback(() => {
    runSeqRef.current += 1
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
    const canRetry = items.some((it) => it.status === 'error' && !SKIPPED_ERRORS.has(it.error ?? ''))
    const scanPercent =
      scan && scan.total > 0 ? Math.min(100, Math.round((scan.processed / scan.total) * 100)) : 0
    return { busy, totalBytes, loadedBytes, percent, doneCount, errorCount, canRetry, scanPercent }
  }, [items, phase, scan])

  return {
    items,
    phase,
    scan,
    summary,
    ...stats,
    beginUpload,
    retryFailed,
    reset,
    abort: () => abortRef.current?.abort(),
  }
}
