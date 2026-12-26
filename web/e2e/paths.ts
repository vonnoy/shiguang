// E2E 测试共享路径：Playwright 配置、globalSetup 与测试用例都从这里取，避免三处各写一份。
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const E2E_DIR = path.dirname(fileURLToPath(import.meta.url))
/** 测试期间的临时媒体目录 / 数据目录都放在 e2e/.tmp 下（已 gitignore） */
export const TMP_DIR = path.join(E2E_DIR, '.tmp')
export const MEDIA_DIR = path.join(TMP_DIR, 'media')
export const DATA_DIR = path.join(TMP_DIR, 'data')
/** globalSetup 生成的小 PNG 夹具 */
export const FIXTURE_PNG = path.join(TMP_DIR, 'fixture.png')
