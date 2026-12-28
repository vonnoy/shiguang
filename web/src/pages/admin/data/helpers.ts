// 后台「数据」页公共格式化函数。
export function formatClock(ts: number): string {
  if (!ts) return ''
  return new Date(ts * 1000).toLocaleString('zh-CN', { hour12: false })
}
