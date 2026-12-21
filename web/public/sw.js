/* 拾光 PWA Service Worker：缓存静态资源与离线页面外壳；API/媒体流始终回源不缓存。
 * __SW_VERSION__ 会在 vite build 时替换为产物指纹，发版自动淘汰旧缓存。 */
const VERSION = '__SW_VERSION__'
const CACHE_PREFIX = 'shiguang-shell-'
const CACHE = CACHE_PREFIX + VERSION
const SHELL = ['/', '/manifest.webmanifest', '/favicon-32.png', '/apple-touch-icon.png']

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL.map((url) => new Request(url, { cache: 'reload' }))))
      .then(() => self.skipWaiting()),
  )
})

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k.startsWith(CACHE_PREFIX) && k !== CACHE)
            .map((k) => caches.delete(k)),
        ),
      )
      .then(() => self.clients.claim()),
  )
})

function putInCache(request, response) {
  if (!response || !response.ok || response.type !== 'basic') return
  const copy = response.clone()
  caches
    .open(CACHE)
    .then((c) => c.put(request, copy))
    .catch(() => {})
}

self.addEventListener('fetch', (event) => {
  const req = event.request
  if (req.method !== 'GET') return
  const url = new URL(req.url)
  if (url.origin !== self.location.origin) return
  // API、媒体与上传不缓存（隐私与实时性）
  if (url.pathname.startsWith('/api/')) return

  // 页面导航：网络优先，离线回退到缓存外壳
  if (req.mode === 'navigate') {
    event.respondWith(
      fetch(req)
        .then((res) => {
          if (res.ok) {
            const copy = res.clone()
            caches
              .open(CACHE)
              .then((c) => c.put('/', copy))
              .catch(() => {})
          }
          return res
        })
        .catch(() => caches.match('/')),
    )
    return
  }

  // manifest 网络优先（发版后及时更新），失败回退缓存
  if (url.pathname === '/manifest.webmanifest') {
    event.respondWith(
      fetch(req)
        .then((res) => {
          putInCache(req, res)
          return res
        })
        .catch(() => caches.match(req)),
    )
    return
  }

  // 带内容哈希的 assets 及其它静态图标：缓存优先
  if (
    url.pathname.startsWith('/assets/') ||
    /\.(png|ico|svg|webmanifest)$/.test(url.pathname)
  ) {
    event.respondWith(
      caches.match(req).then((cached) => {
        if (cached) return cached
        return fetch(req).then((res) => {
          putInCache(req, res)
          return res
        })
      }),
    )
  }
})
