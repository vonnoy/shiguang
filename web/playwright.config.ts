// Playwright E2E 配置：单 worker 顺序跑冒烟与视觉回归，用一个真实后端进程 + 临时数据目录。
// 运行前需要：web/dist 已构建（npm run build）且仓库根目录已 cargo build。
//
// 视觉基线生成（Linux，与 CI ubuntu 一致）时可连接外部已启动的服务：
//   E2E_EXTERNAL_SERVER=1 E2E_BASE_URL=http://<host>:18787 npx playwright test visual.spec.ts --update-snapshots
import path from 'node:path'
import { defineConfig } from '@playwright/test'
import { DATA_DIR, E2E_DIR, MEDIA_DIR } from './e2e/paths'

const port = 18787
const webDir = path.resolve(E2E_DIR, '..', 'dist')
const externalServer = process.env.E2E_EXTERNAL_SERVER === '1'

export default defineConfig({
  testDir: './e2e',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  // 用例之间有先后依赖（上传后时间轴才有内容），固定单 worker 顺序执行
  fullyParallel: false,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  outputDir: './e2e/.tmp/test-results',
  use: {
    baseURL: process.env.E2E_BASE_URL ?? `http://127.0.0.1:${port}`,
    // 固定浏览器语言与时区，保证不同机器上日期 / 时钟渲染一致（截图基线按平台区分）
    locale: 'zh-CN',
    timezoneId: 'UTC',
    colorScheme: 'light',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: externalServer
    ? undefined
    : {
        command: 'node e2e/start-server.mjs',
        url: `http://127.0.0.1:${port}/api/health`,
        reuseExistingServer: false,
        timeout: 60_000,
        stdout: 'pipe',
        stderr: 'pipe',
        env: {
          SHIGUANG_DEPLOY_MODE: 'public',
          SHIGUANG_ADMIN_PASSWORD: 'test-password-123',
          SHIGUANG_UPLOAD_PASSWORD: 'test-password-123',
          SHIGUANG_MEDIA_DIR: MEDIA_DIR,
          SHIGUANG_DATA_DIR: DATA_DIR,
          SHIGUANG_WEB_MODE: 'static',
          SHIGUANG_WEB_DIR: webDir,
          SHIGUANG_BIND: '127.0.0.1',
          SHIGUANG_PORT: String(port),
          SHIGUANG_HTTPS_PORT: '0',
          SHIGUANG_HTTP3: 'off',
          SHIGUANG_BACKUP_HOURS: '0',
          SHIGUANG_SLOW_STEP_MS: '0',
          SHIGUANG_SLOW_REQUEST_MS: '0',
          RUST_LOG: 'warn',
        },
      },
})
