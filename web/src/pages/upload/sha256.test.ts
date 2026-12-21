import { describe, expect, it } from 'vitest'
import { Sha256, sha256FileHex, sha256Hex } from './sha256'

describe('incremental sha256', () => {
  it('matches known test vectors', () => {
    expect(sha256Hex('')).toBe('e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855')
    expect(sha256Hex('abc')).toBe(
      'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad',
    )
    expect(sha256Hex('a'.repeat(1_000_000))).toBe(
      'cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0',
    )
  })

  it('is stable across arbitrary chunk boundaries', () => {
    const data = new TextEncoder().encode('shiguang-拾光-'.repeat(300))
    const one = new Sha256().update(data).digestHex()
    const chunked = new Sha256()
    for (let i = 0; i < data.length; i += 17) chunked.update(data.subarray(i, i + 17))
    expect(chunked.digestHex()).toBe(one)
    expect(one).toBe(sha256Hex(data))
  })

  it('hashes a Blob in slices', async () => {
    const blob = new Blob(['hello ', 'world'])
    expect(await sha256FileHex(blob, 4)).toBe(sha256Hex('hello world'))
  })
})
