import type { LucideIcon } from 'lucide-react'
import { Sheet } from './Sheet'

export interface ActionSheetItem {
  key: string
  label: string
  description?: string
  icon?: LucideIcon
  danger?: boolean
  disabled?: boolean
  onClick: () => void
}

interface ActionSheetProps {
  open: boolean
  onClose: () => void
  title?: string
  subtitle?: string
  items: ActionSheetItem[]
}

/** 长按 / 右键 / “更多”统一操作菜单：底部抽屉，每项带图标与可读说明。 */
export function ActionSheet({ open, onClose, title, subtitle, items }: ActionSheetProps) {
  return (
    <Sheet open={open} onClose={onClose} title={title} subtitle={subtitle} className="action-sheet">
      <div className="action-sheet__list">
        {items.map((item) => {
          const Icon = item.icon
          return (
            <button
              key={item.key}
              type="button"
              className={`action-row ${item.danger ? 'is-danger' : ''}`}
              disabled={item.disabled}
              onClick={() => {
                onClose()
                // 等抽屉收起动画开始后再执行动作，避免当前弹层状态与下一个弹层冲突
                window.setTimeout(() => item.onClick(), 60)
              }}
            >
              {Icon && (
                <span className="action-row__icon" aria-hidden="true">
                  <Icon size={19} strokeWidth={1.8} />
                </span>
              )}
              <span className="action-row__text">
                <span className="action-row__label">{item.label}</span>
                {item.description && <span className="action-row__desc">{item.description}</span>}
              </span>
            </button>
          )
        })}
      </div>
      <button type="button" className="btn action-sheet__cancel" onClick={onClose}>
        取消
      </button>
    </Sheet>
  )
}
