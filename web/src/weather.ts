import { useCallback, useEffect, useState } from 'react'

/**
 * 天气皮肤：当前手动切换并保存到 localStorage；
 * 可通过 registerWeatherProvider 接入异步天气源，启动时及之后每 30 分钟刷新一次。
 */

export type Weather =
  'sunny' | 'cloudy' | 'rainy' | 'thunder' | 'snowy' | 'foggy' | 'sunset' | 'starry'

export const WEATHERS: Weather[] = [
  'sunny',
  'cloudy',
  'rainy',
  'thunder',
  'snowy',
  'foggy',
  'sunset',
  'starry',
]

export const WEATHER_LABELS: Record<Weather, string> = {
  sunny: '晴',
  cloudy: '多云',
  rainy: '雨',
  thunder: '雷雨',
  snowy: '雪',
  foggy: '雾',
  sunset: '晚霞',
  starry: '星空',
}

export function isWeather(v: unknown): v is Weather {
  return typeof v === 'string' && (WEATHERS as string[]).includes(v)
}

const STORAGE_KEY = 'shiguang.weather'
const AUTO_WEATHER_KEY = 'shiguang.weather.auto'
const DEFAULT_WEATHER: Weather = 'rainy'
const REFRESH_MS = 30 * 60 * 1000

export type WeatherProvider = () => Promise<Weather | null>

let provider: WeatherProvider | null = null

/** 注册天气数据源（未来接天气 API 的入口）。传 null 取消注册。 */
export function registerWeatherProvider(p: WeatherProvider | null) {
  provider = p
}

export function hasWeatherProvider(): boolean {
  return provider !== null
}

/** 是否允许自动定位并请求外部天气服务（默认开启，用户可在天气切换器里关闭）。 */
export function isAutoWeatherEnabled(): boolean {
  try {
    const v = globalThis.localStorage?.getItem(AUTO_WEATHER_KEY)
    return v !== '0'
  } catch {
    return true
  }
}

export function setAutoWeatherEnabled(enabled: boolean) {
  try {
    globalThis.localStorage?.setItem(AUTO_WEATHER_KEY, enabled ? '1' : '0')
  } catch {
    // 隐私模式忽略
  }
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent('shiguang:auto-weather', { detail: enabled }))
  }
}

export function getSavedWeather(): Weather {
  try {
    const v = window.localStorage.getItem(STORAGE_KEY)
    if (isWeather(v)) return v
  } catch {
    // 隐私模式忽略
  }
  return DEFAULT_WEATHER
}

function persistWeather(w: Weather) {
  try {
    window.localStorage.setItem(STORAGE_KEY, w)
  } catch {
    // ignore
  }
}

function applyWeatherToDom(w: Weather) {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.weather = w
  }
}

export function useWeather() {
  const [weather, setWeatherState] = useState<Weather>(() => {
    const w = getSavedWeather()
    applyWeatherToDom(w)
    return w
  })
  const [source, setSource] = useState<'manual' | 'api'>('manual')
  const [autoEnabled, setAutoEnabledState] = useState(() => isAutoWeatherEnabled())

  useEffect(() => {
    const onAuto = (e: Event) => {
      const enabled = Boolean((e as CustomEvent<boolean>).detail)
      setAutoEnabledState(enabled)
      if (!enabled) setSource('manual')
    }
    window.addEventListener('shiguang:auto-weather', onAuto)
    return () => window.removeEventListener('shiguang:auto-weather', onAuto)
  }, [])

  useEffect(() => {
    if (!provider || !autoEnabled) return
    let alive = true
    const refresh = async () => {
      try {
        const w = await provider?.()
        if (alive && isWeather(w)) {
          setWeatherState(w)
          applyWeatherToDom(w)
          setSource('api')
        }
      } catch {
        // 天气 API 挂了就保持当前皮肤
      }
    }
    void refresh()
    const timer = window.setInterval(refresh, REFRESH_MS)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [autoEnabled])

  const setWeather = useCallback((w: Weather) => {
    setWeatherState(w)
    applyWeatherToDom(w)
    persistWeather(w)
    setSource('manual')
  }, [])

  const setAutoEnabled = useCallback((enabled: boolean) => {
    setAutoWeatherEnabled(enabled)
    setAutoEnabledState(enabled)
    if (!enabled) setSource('manual')
  }, [])

  return { weather, setWeather, source, autoEnabled, setAutoEnabled }
}
