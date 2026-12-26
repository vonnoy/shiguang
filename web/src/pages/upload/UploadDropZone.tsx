// 上传来源区：拖拽投放区 + 「选择照片和视频 / 选择整个文件夹 / 拍照 / 录像」入口。
//
// 注意「选择文件」的 <input type="file"> 都藏在 <label> 里：点 label 等于点 input。
// 选完文件后浏览器触发 input 的 change 事件，由 UploadPage 里绑定的监听器统一处理。
// 很多原生兼容性细节（iOS 的 accept / capture 行为）在注释里写明了原因，改之前先读。
import {
  FolderOpen,
  ImagePlus,
  Images,
  RefreshCw,
  ShieldCheck,
  UploadCloud,
  Zap,
} from 'lucide-react'

interface DropZoneProps {
  /** iPhone / iPad：决定 accept 与 capture 的取值（见下方注释） */
  isIOS: boolean
  /** 触屏设备：才显示「拍照」「录像」 */
  isCoarse: boolean
  /** 上传进行中（禁止再选文件 / 拖入） */
  busy: boolean
  dragOver: boolean
  /** 系统文件选择器等待状态：iOS 多选视频 / iCloud 原片下载需要较长时间 */
  pickerWaiting: 'idle' | 'waiting' | 'timeout'
  /** 拖拽投放区容器引用（UploadPage 用它判断拖出边界） */
  dropRef: React.RefObject<HTMLElement | null>
  /** 「选择整个文件夹」input 引用（UploadPage 会在选择器打开前清空 value） */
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
        e.preventDefault() // 不阻止默认行为的话浏览器会直接打开拖进来的文件
        if (!busy) onSetDragOver(true)
      }}
      onDragLeave={(e) => {
        // 拖到子元素上也会触发 dragLeave，用 contains 判断是否真的离开了投放区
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
      <div className="upload-drop__hero">
        <div className="upload-drop__icon" aria-hidden="true">
          <span className="upload-drop__icon-halo" />
          <UploadCloud size={30} strokeWidth={1.6} />
        </div>
        <div className="upload-drop__title">把照片或视频拖到这里</div>
        <div className="upload-drop__hint">
          或从下方选择来源 · 单个文件最大 4 GB · 相同内容自动跳过
        </div>
      </div>

      <div className="upload-actions">
        <label
          className={`btn btn--primary upload-btn upload-btn--main ${busy ? 'is-disabled' : ''}`}
        >
          <Images size={17} strokeWidth={2} aria-hidden="true" />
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
          <FolderOpen size={16} strokeWidth={1.9} aria-hidden="true" />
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
              <ImagePlus size={16} strokeWidth={1.9} aria-hidden="true" />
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

      <div className="upload-drop__features" aria-hidden="true">
        <span>
          <ShieldCheck size={14} strokeWidth={1.9} /> 原文件保存，不压缩
        </span>
        <span>
          <Zap size={14} strokeWidth={1.9} /> 相同内容自动秒传
        </span>
        <span>
          <RefreshCw size={14} strokeWidth={1.9} /> 大文件分片续传
        </span>
      </div>

      {pickerWaiting !== 'idle' && (
        <div
          className={`upload-picker-status ${pickerWaiting === 'timeout' ? 'is-timeout' : ''}`}
          role="status"
        >
          {pickerWaiting === 'waiting' && (
            <span className="upload-picker-status__spinner" aria-hidden="true" />
          )}
          <span>
            {pickerWaiting === 'waiting'
              ? '已打开系统选择器：选好照片/视频后点「添加」。iPhone 导出多个视频 / HEIC、或从 iCloud 下载原片需要一点时间，请稍候，不要关闭页面…'
              : '没有收到文件：可在 iPhone 相册选择器右上角「选项 → 格式」选「当前」再试，或用「拍照」「录像」/「文件」选取。'}
          </span>
        </div>
      )}
      {isIOS && (
        <div className="upload-drop__hint upload-drop__hint--ios">
          iPhone：点「选择照片和视频」后在系统菜单选「照片图库」可多选；想保留原始 HEIC
          或避免转换卡顿，可在相册选择器右上角「选项 →
          格式」选「当前」。录像请点「录像」再选「拍照或录像」，保留原始画质。
        </div>
      )}
    </section>
  )
}
