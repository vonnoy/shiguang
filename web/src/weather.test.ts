import { describe, expect, it } from 'vitest'
import { isWeather } from './weather'

describe('weather helpers', () => {
  it('validates weather keys', () => {
    expect(isWeather('rainy')).toBe(true)
    expect(isWeather('snowy')).toBe(true)
    expect(isWeather('unknown')).toBe(false)
    expect(isWeather(123)).toBe(false)
  })
})

describe('auto weather toggle', () => {
  it('defaults to enabled and persists disable flag', async () => {
    const store = new Map<string, string>()
    // @ts-expect-error 测试环境没有完整 Storage 实现
    globalThis.localStorage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
    }
    const { isAutoWeatherEnabled, setAutoWeatherEnabled } = await import('./weather')
    expect(isAutoWeatherEnabled()).toBe(true)
    setAutoWeatherEnabled(false)
    expect(isAutoWeatherEnabled()).toBe(false)
    setAutoWeatherEnabled(true)
    expect(isAutoWeatherEnabled()).toBe(true)
  })
})
