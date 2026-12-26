import { Component, type ErrorInfo, type ReactNode } from 'react'

interface Props {
  children: ReactNode
}

interface State {
  error: Error | null
}

/** 捕获渲染期异常，避免整页白屏；提供刷新与回到首页。 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null }

  static getDerivedStateFromError(error: Error): State {
    return { error }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error('页面渲染出错', error, info.componentStack)
  }

  render() {
    if (!this.state.error) return this.props.children
    return (
      <div className="error-boundary" role="alert">
        <h1 className="error-boundary__title">页面出了点问题</h1>
        <p className="error-boundary__detail">{this.state.error.message}</p>
        <div className="upload-auth__form">
          <button
            type="button"
            className="btn btn--primary"
            onClick={() => window.location.reload()}
          >
            刷新页面
          </button>
          <a className="btn" href="/">
            回到回忆流
          </a>
        </div>
      </div>
    )
  }
}
