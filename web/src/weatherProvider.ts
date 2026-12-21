import { isAutoWeatherEnabled, isWeather, registerWeatherProvider, type Weather } from './weather'

const COORDS_KEY = 'shiguang.weather.coords'
const INFO_KEY = 'shiguang.weather.info'
const FRESH_MS = 5 * 60 * 1000

export interface WeatherInfo {
  weather: Weather
  code: number
  temperature: number | null
  isDay: boolean
  fetchedAt: number
}

let memoryInfo: WeatherInfo | null = null

function readStoredInfo(): WeatherInfo | null {
  try {
    const raw = window.localStorage.getItem(INFO_KEY)
    if (!raw) return null
    const v = JSON.parse(raw) as Partial<WeatherInfo>
    if (
      isWeather(v.weather) &&
      typeof v.code === 'number' &&
      typeof v.isDay === 'boolean' &&
      typeof v.fetchedAt === 'number'
    ) {
      return {
        weather: v.weather,
        code: v.code,
        temperature: typeof v.temperature === 'number' ? v.temperature : null,
        isDay: v.isDay,
        fetchedAt: v.fetchedAt,
      }
    }
  } catch {
    // ignore
  }
  return null
}

function saveInfo(info: WeatherInfo) {
  memoryInfo = info
  try {
    window.localStorage.setItem(INFO_KEY, JSON.stringify(info))
  } catch {
    // ignore
  }
}

/** 上次成功获取（或缓存）的天气信息，供 TV 模式先渲染再刷新。 */
export function getStoredWeatherInfo(): WeatherInfo | null {
  return memoryInfo ?? readStoredInfo()
}

interface Coords {
  lat: number
  lon: number
}

function loadCoords(): Coords | null {
  try {
    const raw = window.localStorage.getItem(COORDS_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as Partial<Coords>
    if (typeof parsed.lat === 'number' && typeof parsed.lon === 'number') {
      return { lat: parsed.lat, lon: parsed.lon }
    }
  } catch {
    // ignore
  }
  return null
}

function saveCoords(c: Coords) {
  try {
    window.localStorage.setItem(COORDS_KEY, JSON.stringify(c))
  } catch {
    // ignore
  }
}

function getCoords(): Promise<Coords | null> {
  const saved = loadCoords()
  if (saved) return Promise.resolve(saved)
  if (!navigator.geolocation) return Promise.resolve(null)
  return new Promise((resolve) => {
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        const c = { lat: pos.coords.latitude, lon: pos.coords.longitude }
        saveCoords(c)
        resolve(c)
      },
      () => resolve(null),
      { timeout: 8000, maximumAge: 6 * 60 * 60 * 1000 },
    )
  })
}

/** Open-Meteo WMO 天气代码 → 拾光天气皮肤。 */
export function mapWmoWeather(code: number, isDay: boolean): Weather {
  if (code === 0 || code === 1) return isDay ? 'sunny' : 'starry'
  if (code === 2) return isDay ? 'cloudy' : 'starry'
  if (code === 3) return isDay ? 'cloudy' : 'cloudy'
  if (code === 45 || code === 48) return 'foggy'
  if (code >= 51 && code <= 67) return 'rainy'
  if (code >= 71 && code <= 77) return 'snowy'
  if (code >= 80 && code <= 82) return 'rainy'
  if (code >= 85 && code <= 86) return 'snowy'
  if (code >= 95) return 'thunder'
  return isDay ? 'cloudy' : 'cloudy'
}

/** 获取当前天气（含温度）；5 分钟内复用内存/本地缓存，失败返回 null。关闭自动天气时不请求定位/外网。 */
export async function fetchWeatherInfo(): Promise<WeatherInfo | null> {
  if (!isAutoWeatherEnabled()) return null
  const cached = getStoredWeatherInfo()
  if (cached && Date.now() - cached.fetchedAt < FRESH_MS) return cached
  const coords = await getCoords()
  if (!coords) return null
  const url =
    'https://api.open-meteo.com/v1/forecast' +
    `?latitude=${coords.lat.toFixed(3)}&longitude=${coords.lon.toFixed(3)}` +
    '&current_weather=true&timezone=auto'
  const res = await fetch(url, { cache: 'no-store' })
  if (!res.ok) return null
  const data = (await res.json()) as {
    current_weather?: { weathercode?: number; temperature?: number; is_day?: number }
  }
  const cw = data.current_weather
  if (!cw || typeof cw.weathercode !== 'number') return null
  const info: WeatherInfo = {
    weather: mapWmoWeather(cw.weathercode, cw.is_day !== 0),
    code: cw.weathercode,
    temperature: typeof cw.temperature === 'number' ? cw.temperature : null,
    isDay: cw.is_day !== 0,
    fetchedAt: Date.now(),
  }
  saveInfo(info)
  return info
}

/** 注册真实天气源（浏览器定位 + Open-Meteo）；定位不可用时保持手动皮肤。 */
export function setupAutoWeather() {
  registerWeatherProvider(async () => (await fetchWeatherInfo())?.weather ?? null)
}
