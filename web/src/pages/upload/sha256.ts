/**
 * 增量 SHA-256（FIPS 180-4）：按块 update，最后 digestHex()。
 * 用于上传前在浏览器端计算文件哈希（秒传预检查），避免把上百 MB 文件一次性读进内存。
 */

const K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
])

const rotr = (x: number, n: number) => (x >>> n) | (x << (32 - n))

export class Sha256 {
  private h = new Uint32Array([
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
  ])
  private buffer = new Uint8Array(64)
  private bufferLen = 0
  private totalBytes = 0
  private w = new Uint32Array(64)

  update(data: Uint8Array): this {
    this.totalBytes += data.length
    let offset = 0
    if (this.bufferLen > 0) {
      const take = Math.min(64 - this.bufferLen, data.length)
      this.buffer.set(data.subarray(0, take), this.bufferLen)
      this.bufferLen += take
      offset = take
      if (this.bufferLen === 64) {
        this.compress(this.buffer, 0)
        this.bufferLen = 0
      }
    }
    while (offset + 64 <= data.length) {
      this.compress(data, offset)
      offset += 64
    }
    if (offset < data.length) {
      this.buffer.set(data.subarray(offset), 0)
      this.bufferLen = data.length - offset
    }
    return this
  }

  private compress(block: Uint8Array, offset: number) {
    const w = this.w
    for (let i = 0; i < 16; i++) {
      const j = offset + i * 4
      w[i] = (block[j] << 24) | (block[j + 1] << 16) | (block[j + 2] << 8) | block[j + 3]
    }
    for (let i = 16; i < 64; i++) {
      const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3)
      const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10)
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0
    }
    const h = this.h
    let a = h[0]
    let b = h[1]
    let c = h[2]
    let d = h[3]
    let e = h[4]
    let f = h[5]
    let g = h[6]
    let hh = h[7]
    for (let i = 0; i < 64; i++) {
      const S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)
      const ch = (e & f) ^ (~e & g)
      const t1 = (hh + S1 + ch + K[i] + w[i]) >>> 0
      const S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)
      const maj = (a & b) ^ (a & c) ^ (b & c)
      const t2 = (S0 + maj) >>> 0
      hh = g
      g = f
      f = e
      e = (d + t1) >>> 0
      d = c
      c = b
      b = a
      a = (t1 + t2) >>> 0
    }
    h[0] = (h[0] + a) >>> 0
    h[1] = (h[1] + b) >>> 0
    h[2] = (h[2] + c) >>> 0
    h[3] = (h[3] + d) >>> 0
    h[4] = (h[4] + e) >>> 0
    h[5] = (h[5] + f) >>> 0
    h[6] = (h[6] + g) >>> 0
    h[7] = (h[7] + hh) >>> 0
  }

  digestHex(): string {
    const bitLenLo = (this.totalBytes * 8) >>> 0
    const bitLenHi = Math.floor(this.totalBytes / 0x20000000) >>> 0
    // padding: 0x80 + zeros + 64bit length
    const padLen = this.bufferLen < 56 ? 56 - this.bufferLen : 120 - this.bufferLen
    const pad = new Uint8Array(padLen + 8)
    pad[0] = 0x80
    pad[padLen] = (bitLenHi >>> 24) & 0xff
    pad[padLen + 1] = (bitLenHi >>> 16) & 0xff
    pad[padLen + 2] = (bitLenHi >>> 8) & 0xff
    pad[padLen + 3] = bitLenHi & 0xff
    pad[padLen + 4] = (bitLenLo >>> 24) & 0xff
    pad[padLen + 5] = (bitLenLo >>> 16) & 0xff
    pad[padLen + 6] = (bitLenLo >>> 8) & 0xff
    pad[padLen + 7] = bitLenLo & 0xff
    const savedTotal = this.totalBytes
    this.update(pad)
    this.totalBytes = savedTotal
    let out = ''
    for (let i = 0; i < 8; i++) out += this.h[i].toString(16).padStart(8, '0')
    return out
  }
}

export function sha256Hex(data: Uint8Array | string): string {
  const h = new Sha256()
  if (typeof data === 'string') h.update(new TextEncoder().encode(data))
  else h.update(data)
  return h.digestHex()
}

/** 分块读取文件计算 SHA-256（每次只读 slice 大小，内存占用恒定）。 */
export async function sha256FileHex(file: Blob, chunkSize = 4 * 1024 * 1024): Promise<string> {
  const hasher = new Sha256()
  for (let offset = 0; offset < file.size; offset += chunkSize) {
    const buf = await file.slice(offset, Math.min(file.size, offset + chunkSize)).arrayBuffer()
    hasher.update(new Uint8Array(buf))
  }
  return hasher.digestHex()
}
