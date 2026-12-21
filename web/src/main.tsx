import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { MotionConfig } from 'motion/react'
import App from './App'
import { ErrorBoundary } from './components/ErrorBoundary'
import { ToastProvider } from './components/ui/Toast'
import { ThemeProvider } from './theme'
import './styles/tokens.css'
import './styles/base.css'
import './styles/features.css'
import './styles/theme.css'
import './styles-appletv.css'
import './styles-weather.css'
import './styles-apple.css'
import './styles/components.css'
import './styles/orbit.css'
import './styles/admin.css'

if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  window.addEventListener('load', () => {
    void navigator.serviceWorker.register('/sw.js').catch(() => {})
  })
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ThemeProvider>
      <ToastProvider>
        <MotionConfig reducedMotion="user">
          <ErrorBoundary>
            <App />
          </ErrorBoundary>
        </MotionConfig>
      </ToastProvider>
    </ThemeProvider>
  </StrictMode>,
)
