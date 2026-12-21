/**
 * 设备标识（设备维度隐藏）。
 * 首次访问生成一个随机 viewer_id 存 localStorage，之后所有 API 请求都在 X-Viewer-Id 里带上它；
 * 隐藏记录绑定这个 id：同一台设备刷新后仍然隐藏，换一台设备（另一个 id）不受影响。
 * 不做登录、不做 Cookie，清掉浏览器数据就相当于换了一台新设备。
 */

const KEY = 'shiguang.viewer_id'
let cached: string | null = null

function generate(): string {
  const c = globalThis.crypto
  if (c && typeof c.randomUUID === 'function') return c.randomUUID()
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}-${Math.random().toString(36).slice(2, 10)}`
}

export function getViewerId(): string {
  if (cached) return cached
  try {
    const saved = window.localStorage.getItem(KEY)
    if (saved && /^[A-Za-z0-9._-]{1,64}$/.test(saved)) {
      cached = saved
      return saved
    }
  } catch {
    // 隐私模式忽略
  }
  const id = generate()
  try {
    window.localStorage.setItem(KEY, id)
  } catch {
    // ignore
  }
  cached = id
  return id
}
