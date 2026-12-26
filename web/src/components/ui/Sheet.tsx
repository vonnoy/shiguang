import { X } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { type ReactNode, useEffect } from 'react'
import { createPortal } from 'react-dom'
import { useDialogFocus } from './useDialogFocus'

interface SheetProps {
  open: boolean
  onClose: () => void
  title?: string
  subtitle?: string
  children: ReactNode
  /** 底部抽屉（默认）或居中弹层；桌面端 Bottom Sheet 也会居中显示成卡片 */
  variant?: 'sheet' | 'center'
  className?: string
  /** 是否显示标题栏关闭按钮 */
  showClose?: boolean
}

/**
 * 统一的底部抽屉 / 弹层：
 * - 手机端从底部滑出、可下拉关闭（拖拽超过阈值或快速下滑）
 * - 桌面端居中显示为玻璃卡片
 * - 支持 Esc、点击遮罩关闭、锁定背景滚动
 */
export function Sheet({
  open,
  onClose,
  title,
  subtitle,
  children,
  variant = 'sheet',
  className = '',
  showClose = true,
}: SheetProps) {
  const panelRef = useDialogFocus<HTMLDivElement>(open)
  useEffect(() => {
    if (!open) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    const prev = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    return () => {
      window.removeEventListener('keydown', onKey)
      document.body.style.overflow = prev
    }
  }, [open, onClose])

  return createPortal(
    <AnimatePresence>
      {open && (
        <div className={`sheet-root sheet-root--${variant}`}>
          <motion.div
            className="sheet-backdrop"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.18 }}
            onClick={onClose}
          />
          <motion.div
            ref={panelRef}
            tabIndex={-1}
            className={`sheet-panel glass ${className}`}
            role="dialog"
            aria-modal="true"
            aria-label={title ?? '面板'}
            initial={{
              y: variant === 'sheet' ? '100%' : 24,
              opacity: variant === 'sheet' ? 1 : 0,
              scale: variant === 'sheet' ? 1 : 0.96,
            }}
            animate={{ y: 0, opacity: 1, scale: 1 }}
            exit={{ y: variant === 'sheet' ? '100%' : 16, opacity: 0 }}
            transition={{ type: 'spring', stiffness: 420, damping: 38 }}
            drag={variant === 'sheet' ? 'y' : false}
            dragConstraints={{ top: 0, bottom: 0 }}
            dragElastic={{ top: 0, bottom: 0.45 }}
            onDragEnd={(_, info) => {
              if (info.offset.y > 110 || info.velocity.y > 650) onClose()
            }}
          >
            <div className="sheet-grab" aria-hidden="true" />
            {(title || showClose) && (
              <div className="sheet-head">
                <div className="sheet-head__text">
                  {title && <div className="sheet-title">{title}</div>}
                  {subtitle && <div className="sheet-subtitle">{subtitle}</div>}
                </div>
                {showClose && (
                  <button
                    type="button"
                    className="icon-btn icon-btn--sm"
                    onClick={onClose}
                    aria-label="关闭"
                  >
                    <X size={18} strokeWidth={1.8} />
                  </button>
                )}
              </div>
            )}
            <div className="sheet-body">{children}</div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>,
    document.body,
  )
}
