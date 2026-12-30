// E2E 环境准备：清空并重建 e2e/.tmp，生成一张 64×64 的合法 PNG 作为上传夹具。
// 在启动后端之前调用（start-server.mjs），保证服务启动时媒体目录 / 数据目录已经存在。
//
// 夹具细节（保证冒烟与视觉回归截图确定性）：
// - 渐变图案（非纯色），缩略图 / 封面裁切类视觉回归能看出差异；
// - PNG eXIf 块写入固定拍摄时间 2099-12-31 12:00:00：扫描器解析到 EXIF 时间后，
//   时间轴分组 / 详情页拍摄时间 / 后台队列日期在每一天运行都完全一致
//   （放在未来年份，不会出现在「那年今日」里）。
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { deflateSync } from 'node:zlib'

const E2E_DIR = import.meta.dirname
export const TMP_DIR = path.join(E2E_DIR, '.tmp')
export const MEDIA_DIR = path.join(TMP_DIR, 'media')
export const DATA_DIR = path.join(TMP_DIR, 'data')
export const FIXTURE_PNG = path.join(TMP_DIR, 'fixture.png')

/** 夹具的固定拍摄时间（相机本地时间，EXIF 格式），未来日期避免触发「那年今日」 */
export const FIXTURE_EXIF_DATETIME = '2099:12:31 12:00:00'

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

/**
 * 构造只含 DateTimeOriginal 的最小 TIFF/EXIF 数据（PNG eXIf 块内容，不含 `Exif\0\0` 前缀）：
 * IFD0 里的 ExifIFDPointer(0x8769) 指向 Exif IFD，Exif IFD 里放 DateTimeOriginal(0x9003)。
 */
function buildExifTiff() {
  const value = Buffer.from(`${FIXTURE_EXIF_DATETIME}\0`, 'ascii') // 20 字节
  const ifd0Offset = 8
  const exifIfdOffset = 26
  const valueOffset = 44
  const buf = Buffer.alloc(valueOffset + value.length)
  buf.write('II', 0, 'ascii')
  buf.writeUInt16LE(42, 2) // TIFF 魔数
  buf.writeUInt32LE(ifd0Offset, 4)
  // IFD0：1 个条目 —— ExifIFDPointer（LONG，count 1，值 = Exif IFD 偏移）
  buf.writeUInt16LE(1, ifd0Offset)
  buf.writeUInt16LE(0x8769, ifd0Offset + 2)
  buf.writeUInt16LE(4, ifd0Offset + 4)
  buf.writeUInt32LE(1, ifd0Offset + 6)
  buf.writeUInt32LE(exifIfdOffset, ifd0Offset + 10)
  buf.writeUInt32LE(0, ifd0Offset + 14) // 下一个 IFD 无
  // Exif IFD：1 个条目 —— DateTimeOriginal（ASCII，count 20，值 = 字符串偏移）
  buf.writeUInt16LE(1, exifIfdOffset)
  buf.writeUInt16LE(0x9003, exifIfdOffset + 2)
  buf.writeUInt16LE(2, exifIfdOffset + 4)
  buf.writeUInt32LE(value.length, exifIfdOffset + 6)
  buf.writeUInt32LE(valueOffset, exifIfdOffset + 10)
  buf.writeUInt32LE(0, exifIfdOffset + 14)
  value.copy(buf, valueOffset)
  return buf
}

/**
 * 生成一张 64×64 渐变 RGB PNG（8 位深，单个 IDAT 块），附带固定拍摄时间的 eXIf 块。
 * variant=1 反转渐变方向（内容是另一张图，用于「一起看」多条目同步测试）。
 */
export function buildFixturePng(variant = 0) {
  const width = 64
  const height = 64
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(width, 0)
  ihdr.writeUInt32BE(height, 4)
  ihdr[8] = 8 // 位深
  ihdr[9] = 2 // 颜色类型：RGB
  // 每行 = 过滤类型字节（0 = None）+ width 个 RGB 像素；颜色由坐标确定（纯函数，跨平台一致）
  const raw = Buffer.alloc(height * (1 + width * 3))
  for (let y = 0; y < height; y++) {
    const rowStart = y * (1 + width * 3)
    raw[rowStart] = 0
    for (let x = 0; x < width; x++) {
      const p = rowStart + 1 + x * 3
      const r = Math.round((x / (width - 1)) * 255)
      const g = Math.round((y / (height - 1)) * 255)
      raw[p] = variant ? 255 - r : r
      raw[p + 1] = variant ? 255 - g : g
      raw[p + 2] = variant ? 80 : 200
    }
  }
  return Buffer.concat([
    signature,
    pngChunk('IHDR', ihdr),
    pngChunk('eXIf', buildExifTiff()),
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
