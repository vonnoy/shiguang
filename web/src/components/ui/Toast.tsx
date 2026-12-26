import { AnimatePresence, motion } from 'motion/react'
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
} from 'react'
import { createPortal } from 'react-dom'

interface ToastAction {
  label: string
  onClick: () => void
}

interface ToastItem {
  id: number
  message: string
  action?: ToastAction
  tone?: 'default' | 'danger'
}

interface ToastContextValue {
  showToast: (
    message: string,
    opts?: {
      actionLabel?: string
      onAction?: () => void
      duration?: number
      tone?: 'default' | 'danger'
    },
  ) => void
}

const ToastContext = createContext<ToastContextValue | null>(null)

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<ToastItem[]>([])
  const idRef = useRef(1)
  const timersRef = useRef<Map<number, number>>(new Map())

  const dismiss = useCallback((id: number) => {
    const timer = timersRef.current.get(id)
    if (timer !== undefined) {
      window.clearTimeout(timer)
      timersRef.current.delete(id)
    }
    setToasts((prev) => prev.filter((t) => t.id !== id))
  }, [])

  const showToast = useCallback<ToastContextValue['showToast']>(
    (message, opts) => {
      const id = idRef.current++
      const item: ToastItem = {
        id,
        message,
        tone: opts?.tone ?? 'default',
        action:
          opts?.actionLabel && opts.onAction
            ? { label: opts.actionLabel, onClick: opts.onAction }
            : undefined,
      }
      setToasts((prev) => [...prev.slice(-2), item])
      const duration = opts?.duration ?? (item.action ? 5200 : 2600)
      const timer = window.setTimeout(() => dismiss(id), duration)
      timersRef.current.set(id, timer)
    },
    [dismiss],
  )

  const value = useMemo(() => ({ showToast }), [showToast])

  return (
    <ToastContext.Provider value={value}>
      {children}
      {createPortal(
        <div className="toast-stack" aria-live="polite">
          <AnimatePresence>
            {toasts.map((t) => (
              <motion.div
                key={t.id}
                className={`toast-item glass ${t.tone === 'danger' ? 'is-danger' : ''}`}
                role="status"
                initial={{ opacity: 0, y: 18, scale: 0.96 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: 12, scale: 0.97 }}
                transition={{ type: 'spring', stiffness: 460, damping: 34 }}
              >
                <span className="toast-item__text">{t.message}</span>
                {t.action && (
                  <button
                    type="button"
                    className="toast-item__action"
                    onClick={() => {
                      t.action?.onClick()
                      dismiss(t.id)
                    }}
                  >
                    {t.action.label}
                  </button>
                )}
              </motion.div>
            ))}
          </AnimatePresence>
        </div>,
        document.body,
      )}
    </ToastContext.Provider>
  )
}

export function useToast(): ToastContextValue {
  const ctx = useContext(ToastContext)
  if (!ctx) throw new Error('useToast 必须在 ToastProvider 里使用')
  return ctx
}
