import QRCode from 'qrcode'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { adminApi } from '../../api/admin'
import { discoverApi } from '../../api/discover'
import type {
  BackupFileInfo,
  DuplicateGroup,
  HealthOverview,
  MissingItem,
  SimilarGroup,
  TrashItem,
} from '../../api/types'
import { AdminDataSections } from './data/DataSections'
import { formatBytes } from './data/helpers'

/**
 * 后台「数据」：
 * - 健康概览（媒体总数 / 缺失文件 / 无缩略图 / 待自动打标 / 回收站 / 数据占用）
 * - 缺失文件（库里有、磁盘上找不到；可移除记录——不动磁盘文件）
 * - 回收站（软删的媒体，保留 N 天内可恢复 / 彻底删除 / 清空）
 */
export function AdminData({ password }: { password: string }) {
  const [health, setHealth] = useState<HealthOverview | null>(null)
  const [missing, setMissing] = useState<MissingItem[] | null>(null)
  const [trash, setTrash] = useState<TrashItem[] | null>(null)
  const [backups, setBackups] = useState<BackupFileInfo[] | null>(null)
  const [duplicates, setDuplicates] = useState<DuplicateGroup[] | null>(null)
  const [similar, setSimilar] = useState<SimilarGroup[] | null>(null)
  const [similarSelected, setSimilarSelected] = useState<Record<string, number[]>>({})
  const [qrs, setQrs] = useState<Record<string, string>>({})
  const importRef = useRef<HTMLInputElement>(null)
  const [error, setError] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [scanning, setScanning] = useState(false)

  const load = useCallback(async () => {
    try {
      const [h, m, t, b, d, s] = await Promise.all([
        adminApi.data.health(password),
        adminApi.data.missing(password),
        adminApi.data.trash(password),
        adminApi.backups.list(password),
        adminApi.duplicates.list(password),
        adminApi.similar.list(password),
      ])
      setHealth(h)
      setMissing(m)
      setTrash(t)
      setBackups(b)
      setDuplicates(d)
      setSimilar(s)
      // 默认每组保留第一张（按拍摄时间最新），勾选其余待整理
      const defaults: Record<string, number[]> = {}
      for (const g of s) defaults[g.hash] = g.items.slice(1).map((it) => it.id)
      setSimilarSelected(defaults)
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [password])

  useEffect(() => {
    void load()
  }, [load])

  // 生成局域网访问二维码（HTTPS 优先，其次 HTTP）
  useEffect(() => {
    const urls = health?.lan_urls ?? []
    if (urls.length === 0) {
      setQrs({})
      return
    }
    let alive = true
    Promise.all(
      urls.map((url) =>
        QRCode.toDataURL(url, {
          width: 360,
          margin: 1,
          color: { dark: '#0b0f17', light: '#ffffff' },
        }),
      ),
    )
      .then((images) => {
        if (!alive) return
        const map: Record<string, string> = {}
        urls.forEach((u, i) => {
          map[u] = images[i]
        })
        setQrs(map)
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [health?.lan_urls])

  const similarCount = useMemo(
    () => Object.values(similarSelected).flat().length,
    [similarSelected],
  )

  const rescan = async () => {
    setScanning(true)
    setMessage(null)
    try {
      await discoverApi.scanTrigger()
      // 轮询扫描进度
      const deadline = Date.now() + 60000
      for (;;) {
        await new Promise((r) => setTimeout(r, 400))
        const st = await discoverApi.scanStatus()
        if (!st.running && st.started_at) {
          setMessage(
            `扫描完成：新增 ${st.added}、更新 ${st.updated}、跳过 ${st.skipped}、失败 ${st.failed}`,
          )
          break
        }
        if (Date.now() > deadline) {
          setMessage('扫描仍在进行中，稍后点刷新查看结果')
          break
        }
      }
      await load()
    } catch (e) {
      setMessage(`扫描失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setScanning(false)
    }
  }

  const createBackup = async () => {
    setBusy(true)
    setMessage(null)
    try {
      const info = await adminApi.backups.create(password)
      setMessage('备份已创建：' + info.name + '（' + formatBytes(info.size) + '）')
      await load()
    } catch (e) {
      setMessage('备份失败：' + (e instanceof Error ? e.message : String(e)))
    } finally {
      setBusy(false)
    }
  }

  const restoreBackup = async (name: string) => {
    if (
      !window.confirm(
        '用备份「' + name + '」恢复数据？当前数据库会先保留一份副本，导入内容将在重启服务后生效。',
      )
    )
      return
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.backups.restore(name, password)
      setMessage(res.message || '备份已暂存，请重启服务完成恢复')
    } catch (e) {
      setMessage('恢复失败：' + (e instanceof Error ? e.message : String(e)))
    } finally {
      setBusy(false)
    }
  }

  const removeBackup = async (name: string) => {
    if (!window.confirm('删除备份「' + name + '」？')) return
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.backups.remove(name, password)
      setMessage('已删除备份「' + name + '」')
      await load()
    } catch (e) {
      setMessage('删除失败：' + (e instanceof Error ? e.message : String(e)))
    } finally {
      setBusy(false)
    }
  }

  const importBackupFile = async (file: File) => {
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.backups.import(file)
      setMessage(res.message || '备份已导入并暂存，请重启服务完成恢复')
      await load()
    } catch (e) {
      setMessage('导入失败：' + (e instanceof Error ? e.message : String(e)))
    } finally {
      setBusy(false)
      if (importRef.current) importRef.current.value = ''
    }
  }

  const waitScanDone = async (timeoutMs = 60000) => {
    const deadline = Date.now() + timeoutMs
    for (;;) {
      await new Promise((r) => setTimeout(r, 400))
      try {
        const st = await discoverApi.scanStatus()
        if (!st.running && st.started_at) return st
      } catch {
        // 轮询抖动继续
      }
      if (Date.now() > deadline) return null
    }
  }

  const relocateMissing = async (item: MissingItem, file: File) => {
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.data.relocateMissing(item.id, file)
      await discoverApi.scanTrigger().catch(() => null)
      await waitScanDone(30000)
      setMessage(`已重新定位「${item.path}」并刷新媒体库`)
      await load()
    } catch (e) {
      setMessage(`重新定位失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const toggleSimilar = (hash: string, id: number) => {
    setSimilarSelected((prev) => {
      const cur = prev[hash] ?? []
      return {
        ...prev,
        [hash]: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id],
      }
    })
  }

  const trashSimilarSelected = async () => {
    const ids = Object.values(similarSelected).flat()
    if (ids.length === 0) return
    if (!window.confirm(`将选中的 ${ids.length} 张相似照片移入回收站？保留期内可恢复。`)) return
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.media.trashMany(ids, password)
      setMessage(`已将 ${res.moved} 张相似照片移入回收站`)
      await load()
    } catch (e) {
      setMessage(`整理失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const restore = async (item: TrashItem) => {
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.data.restoreTrash(item.id, password)
      setMessage(`已恢复「${item.path}」`)
      await load()
    } catch (e) {
      setMessage(`恢复失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const purge = async (item: TrashItem) => {
    if (!window.confirm(`彻底删除「${item.path}」？原文件、缩略图和关联记录都会删除，不可恢复。`))
      return
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.data.purgeTrash(item.id, password)
      setMessage(`已彻底删除「${item.path}」`)
      await load()
    } catch (e) {
      setMessage(`删除失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const emptyTrash = async () => {
    if (!trash || trash.length === 0) return
    if (!window.confirm(`清空回收站里的 ${trash.length} 条媒体？原文件会彻底删除，不可恢复。`))
      return
    setBusy(true)
    setMessage(null)
    try {
      const res = await adminApi.data.emptyTrash(password)
      setMessage(`已清空回收站（彻底删除 ${res.purged} 条）`)
      await load()
    } catch (e) {
      setMessage(`清空失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const removeMissing = async (item: MissingItem) => {
    if (
      !window.confirm(
        `从库里移除「${item.path}」的记录？只删数据库记录和缩略图缓存，不会删除磁盘上的任何文件。`,
      )
    )
      return
    setBusy(true)
    setMessage(null)
    try {
      await adminApi.data.removeMissing(item.id, password)
      setMessage(`已移除缺失记录「${item.path}」`)
      await load()
    } catch (e) {
      setMessage(`移除失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  return (
    <AdminDataSections
      health={health}
      missing={missing}
      trash={trash}
      backups={backups}
      duplicates={duplicates}
      similar={similar}
      similarSelected={similarSelected}
      similarCount={similarCount}
      qrs={qrs}
      error={error}
      message={message}
      busy={busy}
      scanning={scanning}
      importRef={importRef}
      setMessage={setMessage}
      onRescan={() => void rescan()}
      onRefresh={() => void load()}
      onCreateBackup={() => void createBackup()}
      onRestoreBackup={(name) => void restoreBackup(name)}
      onRemoveBackup={(name) => void removeBackup(name)}
      onImportBackup={(file) => void importBackupFile(file)}
      onToggleSimilar={toggleSimilar}
      onTrashSimilar={() => void trashSimilarSelected()}
      onRelocateMissing={(item, file) => void relocateMissing(item, file)}
      onRemoveMissing={(item) => void removeMissing(item)}
      onRestoreTrash={(item) => void restore(item)}
      onPurgeTrash={(item) => void purge(item)}
      onEmptyTrash={() => void emptyTrash()}
    />
  )
}
