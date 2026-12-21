import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'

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
  },
})
