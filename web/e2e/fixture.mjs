// E2E 环境准备：清空并重建 e2e/.tmp，生成一张 64×64 的合法 PNG 作为上传夹具。
// 在启动后端之前调用（start-server.mjs），保证服务启动时媒体目录 / 数据目录已经存在。
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { deflateSync } from 'node:zlib'

const E2E_DIR = import.meta.dirname
export const TMP_DIR = path.join(E2E_DIR, '.tmp')
export const MEDIA_DIR = path.join(TMP_DIR, 'media')
export const DATA_DIR = path.join(TMP_DIR, 'data')
export const FIXTURE_PNG = path.join(TMP_DIR, 'fixture.png')

/** PNG 文件里每个数据块末尾的 CRC32 校验 */
function crc32(buf) {
  let crc = 0xffffffff
  for (const byte of buf) {
    crc ^= byte
    for (let i = 0; i < 8; i++) {
      crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1
    }
  }
  return (crc ^ 0xffffffff) >>> 0
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const typeBuf = Buffer.from(type, 'ascii')
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])))
  return Buffer.concat([len, typeBuf, data, crc])
}

/** 生成一张纯色 RGB PNG（8 位深，单个 IDAT 块） */
export function buildFixturePng() {
  const width = 64
  const height = 64
  const rgb = [47, 111, 237]
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(width, 0)
  ihdr.writeUInt32BE(height, 4)
  ihdr[8] = 8 // 位深
  ihdr[9] = 2 // 颜色类型：RGB
  // 每行 = 过滤类型字节（0 = None）+ width 个 RGB 像素
  const row = Buffer.alloc(1 + width * 3)
  for (let x = 0; x < width; x++) {
    row[1 + x * 3] = rgb[0]
    row[2 + x * 3] = rgb[1]
    row[3 + x * 3] = rgb[2]
  }
  const raw = Buffer.concat(Array.from({ length: height }, () => row))
  return Buffer.concat([
    signature,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', deflateSync(raw)),
    pngChunk('IEND', Buffer.alloc(0)),
  ])
}

/** 清空并重建临时目录 + 写入夹具 PNG */
export function prepare() {
  rmSync(TMP_DIR, { recursive: true, force: true })
  mkdirSync(MEDIA_DIR, { recursive: true })
  mkdirSync(DATA_DIR, { recursive: true })
  writeFileSync(FIXTURE_PNG, buildFixturePng())
}
