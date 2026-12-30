import { describe, expect, it } from 'vitest'
import {
  formatWatchTime,
  pickInviteBase,
  readControlKeyFromHash,
  WATCH_PHOTO_MS,
  watchItemDurationMs,
  watchPositionMs,
} from './watch'

const base = { index: 0, playing: true, position_ms: 1000, server_ts: 100_000 }

describe('watchPositionMs', () => {
  it('playing 时按 serverNow 外推', () => {
    expect(watchPositionMs(base, 100_000, 8000)).toBe(1000)
    expect(watchPositionMs(base, 102_500, 8000)).toBe(3500)
  })

  it('暂停时冻结在 position_ms', () => {
    expect(watchPositionMs({ ...base, playing: false }, 999_999, 8000)).toBe(1000)
  })

  it('夹在条目时长内；时长未知时不夹上界', () => {
    expect(watchPositionMs(base, 200_000, 8000)).toBe(8000)
    expect(watchPositionMs(base, 200_000, null)).toBe(101_000)
  })

  it('本地时钟落后于 server_ts 时不减成负数', () => {
    expect(watchPositionMs(base, 99_000, 8000)).toBe(1000)
    expect(watchPositionMs({ ...base, position_ms: 0 }, 99_000, 8000)).toBe(0)
  })
})

describe('watchItemDurationMs', () => {
  it('照片固定 8 秒；视频取 duration_ms；未知返回 null', () => {
    expect(watchItemDurationMs({ kind: 'photo', duration_ms: null })).toBe(WATCH_PHOTO_MS)
    expect(watchItemDurationMs({ kind: 'video', duration_ms: 12_000 })).toBe(12_000)
    expect(watchItemDurationMs({ kind: 'video', duration_ms: null })).toBeNull()
    expect(watchItemDurationMs(null)).toBeNull()
  })
})

describe('pickInviteBase', () => {
  it('localhost / 127.0.0.1 时优先用局域网 HTTP 地址', () => {
    expect(
      pickInviteBase('http://127.0.0.1:8787', [
        'https://192.168.1.9:8443',
        'http://192.168.1.9:8787',
      ]),
    ).toBe('http://192.168.1.9:8787')
    expect(pickInviteBase('http://localhost:8787', ['http://10.0.0.2:8787'])).toBe(
      'http://10.0.0.2:8787',
    )
  })

  it('局域网地址访问或没有探测到局域网地址时沿用当前 origin', () => {
    expect(pickInviteBase('http://192.168.1.5:8787', ['http://192.168.1.9:8787'])).toBe(
      'http://192.168.1.5:8787',
    )
    expect(pickInviteBase('http://127.0.0.1:8787', [])).toBe('http://127.0.0.1:8787')
    expect(pickInviteBase('not a url', ['http://10.0.0.2:8787'])).toBe('not a url')
  })
})

describe('readControlKeyFromHash', () => {
  it('读取 #k= 控制密钥，没有则返回 undefined', () => {
    expect(readControlKeyFromHash('#k=abc123')).toBe('abc123')
    expect(readControlKeyFromHash('#foo=1&k=xyz')).toBe('xyz')
    expect(readControlKeyFromHash('')).toBeUndefined()
    expect(readControlKeyFromHash('#foo=1')).toBeUndefined()
  })
})

describe('formatWatchTime', () => {
  it('毫秒格式化为 m:ss', () => {
    expect(formatWatchTime(0)).toBe('0:00')
    expect(formatWatchTime(65_000)).toBe('1:05')
    expect(formatWatchTime(-10)).toBe('0:00')
  })
})
