import { useEffect, useState } from 'react'
import { getSavedWeather, WEATHER_LABELS, type Weather } from '../weather'
import { fetchWeatherInfo, getStoredWeatherInfo, type WeatherInfo } from '../weatherProvider'

const REFRESH_MS = 30 * 60 * 1000

/**
 * 当前天气展示（TV 模式用）：
 * 优先使用 Open-Meteo 的真实天气与温度；定位/网络不可用时回退到已保存的手动天气皮肤。
 */
export function useCurrentWeather() {
  const [info, setInfo] = useState<WeatherInfo | null>(() => getStoredWeatherInfo())
  const [manualWeather] = useState<Weather>(() => getSavedWeather())

  useEffect(() => {
    let alive = true
    const refresh = async () => {
      try {
        const next = await fetchWeatherInfo()
        if (alive && next) setInfo(next)
      } catch {
        // 网络失败保留上次信息或手动皮肤
      }
    }
    void refresh()
    const timer = window.setInterval(refresh, REFRESH_MS)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [])

  const weather = info?.weather ?? manualWeather
  return {
    weather,
    label: WEATHER_LABELS[weather],
    temperature: info?.temperature != null ? Math.round(info.temperature) : null,
    hasRealData: !!info,
  }
}
