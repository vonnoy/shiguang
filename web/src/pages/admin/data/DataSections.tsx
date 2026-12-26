// 后台「数据」页：把统计条、工具栏（重新扫描 / 刷新）和 6 张卡片编排在一起。
//
// 每张卡片都是独立的受控展示组件（在 ./cards/ 下），只接收自己需要的数据和回调：
//   HealthStats     顶部统计条（媒体总数 / 缺失 / 无缩略图 / 占用 / 磁盘剩余）
//   QrCard          手机访问二维码
//   SimilarCard     相似照片（勾选后批量移入回收站）
//   BackupCard      备份与恢复
//   DuplicatesCard  重复内容（SHA-256 完全相同）
//   MissingCard     缺失文件（重新定位 / 移除记录）
//   TrashCard       回收站（恢复 / 彻底删除 / 清空）
//
// 所有状态与业务动作（拉取、调接口、确认弹窗后的请求）都在父组件 AdminData 里，
// 这里和 cards/ 里只负责渲染——想改交互逻辑去 AdminData.tsx，想改展示来这里。
import type { RefObject } from 'react'

import type {
  BackupFileInfo,
  DuplicateGroup,
  HealthOverview,
  MissingItem,
  SimilarGroup,
  TrashItem,
} from '../../../api/types'
import { BackupCard } from './cards/BackupCard'
import { DuplicatesCard } from './cards/DuplicatesCard'
import { HealthStats } from './cards/HealthStats'
import { MissingCard } from './cards/MissingCard'
import { QrCard } from './cards/QrCard'
import { SimilarCard } from './cards/SimilarCard'
import { TrashCard } from './cards/TrashCard'

export interface DataSectionsProps {
  health: HealthOverview | null
  missing: MissingItem[] | null
  trash: TrashItem[] | null
  backups: BackupFileInfo[] | null
  duplicates: DuplicateGroup[] | null
  similar: SimilarGroup[] | null
  similarSelected: Record<string, number[]>
  similarCount: number
  qrs: Record<string, string>
  error: string | null
  message: string | null
  busy: boolean
  scanning: boolean
  importRef: RefObject<HTMLInputElement | null>
  setMessage: (m: string | null) => void
  onRescan: () => void
  onRefresh: () => void
  onCreateBackup: () => void
  onRestoreBackup: (name: string) => void
  onRemoveBackup: (name: string) => void
  onImportBackup: (file: File) => void
  onToggleSimilar: (hash: string, id: number) => void
  onTrashSimilar: () => void
  onRelocateMissing: (item: MissingItem, file: File) => void
  onRemoveMissing: (item: MissingItem) => void
  onRestoreTrash: (item: TrashItem) => void
  onPurgeTrash: (item: TrashItem) => void
  onEmptyTrash: () => void
}

/** 后台「数据」页全部卡片与表格渲染（状态与动作由 AdminData 传入）。 */
export function AdminDataSections({
  health,
  missing,
  trash,
  backups,
  duplicates,
  similar,
  similarSelected,
  similarCount,
  qrs,
  error,
  message,
  busy,
  scanning,
  importRef,
  setMessage,
  onRescan,
  onRefresh,
  onCreateBackup,
  onRestoreBackup,
  onRemoveBackup,
  onImportBackup,
  onToggleSimilar,
  onTrashSimilar,
  onRelocateMissing,
  onRemoveMissing,
  onRestoreTrash,
  onPurgeTrash,
  onEmptyTrash,
}: DataSectionsProps) {
  return (
    <div className="admin-panel admin-panel--wide">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}

      {health && <HealthStats health={health} />}

      <div className="admin-toolbar data-toolbar">
        <button
          type="button"
          className="btn btn--small btn--primary"
          disabled={scanning}
          onClick={() => onRescan()}
        >
          {scanning ? '扫描中…' : '重新扫描'}
        </button>
        <button
          type="button"
          className="btn btn--small"
          disabled={busy || scanning}
          onClick={() => onRefresh()}
        >
          刷新
        </button>
        <span className="admin-hint">
          重新扫描会重试没生成缩略图的照片，并重新检查缺失文件（库里有、磁盘上找不到）。
        </span>
      </div>

      {health && <QrCard health={health} qrs={qrs} />}

      <SimilarCard
        similar={similar}
        similarSelected={similarSelected}
        similarCount={similarCount}
        busy={busy}
        onToggleSimilar={onToggleSimilar}
        onTrashSimilar={onTrashSimilar}
      />

      <BackupCard
        backups={backups}
        busy={busy}
        importRef={importRef}
        onCreateBackup={onCreateBackup}
        onImportBackup={onImportBackup}
        onRestoreBackup={onRestoreBackup}
        onRemoveBackup={onRemoveBackup}
      />

      <DuplicatesCard duplicates={duplicates} />

      <MissingCard
        missing={missing}
        busy={busy}
        onRelocateMissing={onRelocateMissing}
        onRemoveMissing={onRemoveMissing}
      />

      <TrashCard
        trash={trash}
        trashDays={health?.trash_days ?? 30}
        busy={busy}
        onRestoreTrash={onRestoreTrash}
        onPurgeTrash={onPurgeTrash}
        onEmptyTrash={onEmptyTrash}
      />
    </div>
  )
}
