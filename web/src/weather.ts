/**
 * 天气皮肤：手动切换并保存到 localStorage；自动天气源在 weatherProvider.ts 中实现，
 * 由 useCurrentWeather / DisplaySettings 直接消费。
 */

export type Weather =
  'sunny' | 'cloudy' | 'rainy' | 'thunder' | 'snowy' | 'foggy' | 'sunset' | 'starry'

const WEATHERS: Weather[] = [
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
