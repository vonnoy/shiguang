import { AArrowUp, CloudSun, Monitor, Moon, Palette, Sun } from 'lucide-react'
import { useState } from 'react'
import { type ThemeMode, useTheme } from '../theme'
import { isAutoWeatherEnabled, setAutoWeatherEnabled } from '../weather'
import { Sheet } from './ui/Sheet'

const MODES: { id: ThemeMode; label: string; icon: typeof Sun }[] = [
  { id: 'system', label: '跟随系统', icon: Monitor },
  { id: 'light', label: '浅色', icon: Sun },
  { id: 'dark', label: '深色', icon: Moon },
]

/** 外观与显示设置内容：可复用于独立弹层与移动端「更多」菜单。 */
export function DisplaySettingsContent() {
  const { mode, setMode, largeText, setLargeText } = useTheme()
  const [autoWeather, setAutoWeather] = useState(() => isAutoWeatherEnabled())

  return (
    <>
      <div className="display-settings__section">
        <div className="display-settings__label">主题外观</div>
        <div className="segmented" role="group" aria-label="主题模式">
          {MODES.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              className={`segmented__item ${mode === id ? 'is-active' : ''}`}
              onClick={() => setMode(id)}
              aria-pressed={mode === id}
            >
              <Icon size={16} strokeWidth={1.8} />
              <span>{label}</span>
            </button>
          ))}
        </div>
        <p className="display-settings__hint">
          深色「深空影院」适合夜晚和看视频；浅色「晨光画廊」更适合白天浏览。
        </p>
      </div>

      <div className="display-settings__section">
        <button
          type="button"
          className="setting-row"
          role="switch"
          aria-checked={largeText}
          onClick={() => setLargeText(!largeText)}
        >
          <span className="setting-row__icon" aria-hidden="true">
            <AArrowUp size={19} strokeWidth={1.8} />
          </span>
          <span className="setting-row__text">
            <span className="setting-row__title">大字模式</span>
            <span className="setting-row__desc">
              默认字号已为长辈放大；开启后标题、正文与按钮再放大一档
            </span>
          </span>
          <span className={`switch ${largeText ? 'is-on' : ''}`} aria-hidden="true" />
        </button>
      </div>

      <div className="display-settings__section">
        <button
          type="button"
          className="setting-row"
          role="switch"
          aria-checked={autoWeather}
          onClick={() => {
            const next = !autoWeather
            setAutoWeather(next)
            setAutoWeatherEnabled(next)
          }}
        >
          <span className="setting-row__icon" aria-hidden="true">
            <CloudSun size={19} strokeWidth={1.8} />
          </span>
          <span className="setting-row__text">
            <span className="setting-row__title">自动获取实时天气</span>
            <span className="setting-row__desc">
              用于电视模式右上角的天气与温度显示；关闭后不定位、不请求 Open-Meteo
            </span>
          </span>
          <span className={`switch ${autoWeather ? 'is-on' : ''}`} aria-hidden="true" />
        </button>
      </div>
    </>
  )
}

/** 顶栏“外观与显示”按钮：主题三态、大字模式、自动天气开关（底部抽屉/居中卡片）。 */
export function DisplaySettingsButton({ className = '' }: { className?: string }) {
  const [open, setOpen] = useState(false)

  return (
    <>
      <button
        type="button"
        className={`icon-btn ${className}`}
        onClick={() => setOpen(true)}
        aria-label="外观与显示设置"
        title="外观与显示"
      >
        <Palette size={19} strokeWidth={1.75} />
      </button>
      <Sheet
        open={open}
        onClose={() => setOpen(false)}
        title="外观与显示"
        subtitle="主题、字号与天气氛围"
        className="display-settings"
      >
        <DisplaySettingsContent />
      </Sheet>
    </>
  )
}
