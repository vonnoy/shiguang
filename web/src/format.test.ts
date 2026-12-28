import { describe, expect, it } from 'vitest'
import { formatBytes, formatMonthDay, formatTakenRange } from './format'

describe('format helpers', () => {
  it('formats month-day strings', () => {
    expect(formatMonthDay('2026-12-14')).toBe('12月14日')
    expect(formatMonthDay('bad')).toBe('bad')
  })

  it('formats taken ranges within month, across months and across years', () => {
    const local = (y: number, m: number, d: number) =>
      Math.floor(new Date(y, m - 1, d, 12).getTime() / 1000)
    expect(formatTakenRange(local(2025, 3, 2), local(2025, 3, 20))).toBe('拍摄于 2025 年 3 月')
    expect(formatTakenRange(local(2025, 3, 20), local(2025, 5, 1))).toBe(
      '拍摄于 2025 年 3 月 – 5 月',
    )
    expect(formatTakenRange(local(2024, 11, 1), local(2025, 1, 2))).toBe(
      '拍摄于 2024 年 11 月 – 2025 年 1 月',
    )
    expect(formatTakenRange(null)).toBe('')
  })

  it('formats byte sizes', () => {
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(2048)).toBe('2.0 KB')
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB')
    expect(formatBytes(2 * 1024 ** 3)).toBe('2.00 GB')
  })
})
