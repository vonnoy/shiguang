import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vitest/config'

/**
 * 构建时把产物指纹写进 dist/sw.js：
 * 每次发版（资源文件名变化）都会生成新的缓存名，旧缓存会在 Service Worker 激活时清理。
 */
function swVersionPlugin(): Plugin {
  let outDir = 'dist'
  return {
    name: 'shiguang-sw-version',
    apply: 'build',
    configResolved(config) {
      outDir = resolve(config.root, config.build.outDir)
    },
    writeBundle(_options, bundle) {
      const fingerprint = createHash('sha256')
        .update(Object.keys(bundle).sort().join('|'))
        .digest('hex')
        .slice(0, 12)
      const swPath = resolve(outDir, 'sw.js')
      try {
        const sw = readFileSync(swPath, 'utf8')
        writeFileSync(swPath, sw.replaceAll('__SW_VERSION__', fingerprint))
      } catch {
        // 构建产物里没有 sw.js 时忽略
      }
    },
  }
}

// 前端部署策略：
// - 开发期（npm run dev）：Vite 把 /api 代理到后端，前端代码里只写相对路径 /api/...
// - 生产期（npm run build）：产物输出到 web/dist，由 axum 同源托管，不需要代理
// - 将来前端独立部署：构建时设 VITE_API_BASE 指向后端地址，后端打开 SHIGUANG_CORS_ALLOW_ORIGIN
export default defineConfig({
  plugins: [react(), swVersionPlugin()],
  test: {
    // 纯函数测试默认跑在 node 环境（快）；需要 DOM 的测试文件顶部写 `// @vitest-environment jsdom`
    environment: 'node',
    // 只跑单元测试文件；e2e/ 下是 Playwright 用例，不能被 vitest 当成单测
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['./src/test/setup.ts'],
    coverage: {
      provider: 'v8',
      reporter: ['text-summary', 'html', 'lcov'],
      include: ['src/**/*.{ts,tsx}'],
      exclude: ['src/**/*.test.{ts,tsx}', 'src/test/**', 'src/vite-env.d.ts'],
    },
  },
  server: {
    proxy: {
      '/api': {
        target: process.env.VITE_PROXY_TARGET ?? 'http://127.0.0.1:8787',
        changeOrigin: false,
      },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    // 把体积大、更新频率低的第三方库拆成独立 chunk：与业务代码分开缓存，
    // 发版时业务 chunk 变了也不用重新下载 react / motion / 图标库。
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            {
              name: 'react',
              test: /node_modules[\\/](react|react-dom|react-router|react-router-dom|scheduler)[\\/]/,
              priority: 20,
            },
            {
              name: 'motion',
              test: /node_modules[\\/](motion|framer-motion|motion-dom|motion-utils)[\\/]/,
              priority: 15,
            },
            {
              name: 'icons',
              test: /node_modules[\\/]lucide-react[\\/]/,
              priority: 10,
            },
            {
              name: 'vendor',
              test: /node_modules[\\/]/,
              priority: 1,
            },
          ],
        },
      },
    },
  },
})
