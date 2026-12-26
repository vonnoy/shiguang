// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  readCompactLevel,
  readDensity,
  readGridStyle,
  readMobileCols,
  saveCompactLevel,
  saveDensity,
  saveGridStyle,
  saveMobileCols,
} from './preferences'

describe('timeline preferences', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('未保存过时返回默认值', () => {
    expect(readMobileCols()).toBe(3)
    expect(readDensity()).toBe('comfortable')
    expect(readGridStyle()).toBe('card')
    expect(readCompactLevel()).toBe('large')
  })

  it('保存后能读回', () => {
    saveMobileCols(2)
    saveDensity('dense')
    saveGridStyle('compact')
    saveCompactLevel('tiny')
    expect(readMobileCols()).toBe(2)
    expect(readDensity()).toBe('dense')
    expect(readGridStyle()).toBe('compact')
    expect(readCompactLevel()).toBe('tiny')
  })

  it('存储里是非法值时回退默认值', () => {
    localStorage.setItem('shiguang.mobileCols', '9')
    localStorage.setItem('shiguang.gridDensity', 'ultra')
    localStorage.setItem('shiguang.gridStyle', 'list')
    localStorage.setItem('shiguang.compactLevel', 'giant')
    expect(readMobileCols()).toBe(3)
    expect(readDensity()).toBe('comfortable')
    expect(readGridStyle()).toBe('card')
    expect(readCompactLevel()).toBe('large')
  })

  it('localStorage 抛异常（隐私模式）时读写都不崩溃', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('storage denied')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('storage denied')
    })
    expect(readDensity()).toBe('comfortable')
    expect(readCompactLevel()).toBe('large')
    expect(() => saveDensity('compact')).not.toThrow()
  })
})
