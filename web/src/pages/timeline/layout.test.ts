import { describe, expect, it } from 'vitest'
import { densityLayout, layoutFor } from './layout'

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
