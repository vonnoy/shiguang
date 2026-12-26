// 启动 E2E 用的后端二进制（由 Playwright webServer 调用）。
// 环境变量（媒体目录 / 数据目录 / 端口 / 口令等）由 playwright.config.ts 的 webServer.env 注入。
import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import path from 'node:path'
import { prepare } from './fixture.mjs'

const root = path.resolve(import.meta.dirname, '..', '..')
const exe = process.platform === 'win32' ? 'shiguang.exe' : 'shiguang'
const bin = path.join(root, 'target', 'debug', exe)

if (!existsSync(bin)) {
  console.error(`找不到后端二进制：${bin}。请先在仓库根目录执行 cargo build。`)
  process.exit(1)
}

// webServer 会在 globalSetup 之前启动，所以临时目录与夹具必须在这里准备好
prepare()

const child = spawn(bin, [], { env: process.env, stdio: 'inherit' })
const stop = () => {
  if (!child.killed) child.kill()
}
process.on('SIGTERM', stop)
process.on('SIGINT', stop)
child.on('exit', (code) => process.exit(code ?? 0))
