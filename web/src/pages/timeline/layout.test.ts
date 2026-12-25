import { describe, expect, it } from 'vitest'
import type { FeedItem } from '../../api/types'
import {
  buildRows,
  compactColumns,
  compactLayout,
  densityLayout,
  layoutFor,
  COMPACT_LEVELS,
} from './layout'

describe('grid density layout', () => {
  const base = layoutFor(1440)

  it('orders cell sizes from dense to spacious', () => {
    const dense = densityLayout(base, 'dense')
    const compact = densityLayout(base, 'compact')
    const comfortable = densityLayout(base, 'comfortable')
    const spacious = densityLayout(base, 'spacious')
    expect(dense.minCell).toBeLessThan(compact.minCell)
    expect(compact.minCell).toBeLessThan(comfortable.minCell)
    expect(comfortable.minCell).toBeLessThan(spacious.minCell)
    expect(dense.gap).toBeLessThanOrEqual(compact.gap)
    expect(spacious.gap).toBeGreaterThan(comfortable.gap)
  })

  it('keeps comfortable identical to the responsive base layout', () => {
    expect(densityLayout(base, 'comfortable')).toBe(base)
  })
})

describe('compact album layout', () => {
  it('removes padding and shrinks the gap to a hairline', () => {
    const layout = compactLayout(layoutFor(390))
    expect(layout.pad).toBeLessThanOrEqual(2)
    expect(layout.gap).toBeLessThanOrEqual(2)
  })

  it('gives more columns as the level gets smaller on every screen width', () => {
    for (const width of [390, 768, 1440, 1920]) {
      const cols = COMPACT_LEVELS.map((level) => compactColumns(width, level))
      for (let i = 1; i < cols.length; i++) {
        expect(cols[i]).toBeGreaterThan(cols[i - 1])
      }
    }
  })

  it('starts at 3 columns on phones and scales up on wide screens', () => {
    expect(compactColumns(390, 'large')).toBe(3)
    expect(compactColumns(1440, 'large')).toBe(6)
    expect(compactColumns(1920, 'tiny')).toBeGreaterThan(compactColumns(1920, 'large'))
  })

  it('packs photos continuously without date headers when headers are disabled', () => {
    const day = 24 * 60 * 60
    const items = Array.from({ length: 6 }, (_, i) => ({
      type: 'media',
      id: i + 1,
      taken_at: 1_700_000_000 + (i < 3 ? i : i + day * 5),
      sort_ts: 0,
    })) as unknown as FeedItem[]
    const rows = buildRows(items, 3, false, false)
    expect(rows.every((r) => r.type === 'grid')).toBe(true)
    expect(rows).toHaveLength(2)
    expect(rows[1]).toMatchObject({ type: 'grid' })
    expect((rows[0] as { cells: unknown[] }).cells).toHaveLength(3)
    expect((rows[1] as { cells: unknown[] }).cells).toHaveLength(3)
  })
})
