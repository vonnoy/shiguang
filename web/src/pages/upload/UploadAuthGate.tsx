// 上传口令验证卡片：服务端开启上传保护（public 模式）且本设备还没通过验证时显示。
//
// 纯受控组件：输入框内容（pwInput）、忙碌状态、错误信息都由 UploadPage 传入；
// 提交后由父组件调用 uploadApi.login()，成功后服务端种下 HttpOnly 会话 Cookie（12 小时有效）。
import { ShieldCheck } from 'lucide-react'

interface UploadAuthGateProps {
  authBusy: boolean
  pwInput: string
  authError: string | null
  onPwInput: (v: string) => void
  onLogin: () => void
}

export function UploadAuthGate({
  authBusy,
  pwInput,
  authError,
  onPwInput,
  onLogin,
}: UploadAuthGateProps) {
  return (
    <section className="upload-auth glass" role="region" aria-label="上传口令">
      <span className="upload-auth__icon" aria-hidden="true">
        <ShieldCheck size={22} strokeWidth={1.8} />
      </span>
      <h2 className="upload-auth__title">需要上传口令</h2>
      <p className="upload-auth__hint">
        服务已开启上传保护，请输入口令。验证后本设备 12 小时内无需重复输入。
      </p>
      <form
        className="upload-auth__form"
        onSubmit={(e) => {
          // 阻止表单默认的整页刷新提交，改由 onLogin 走 ajax
          e.preventDefault()
          onLogin()
        }}
      >
        <input
          type="password"
          value={pwInput}
          onChange={(e) => onPwInput(e.target.value)}
          placeholder="上传口令"
          autoFocus
          disabled={authBusy}
        />
        <button type="submit" className="btn btn--primary" disabled={authBusy || !pwInput}>
          {authBusy ? '验证中…' : '验证'}
        </button>
      </form>
      {authError && <p className="upload-auth__error">{authError}</p>}
    </section>
  )
}
