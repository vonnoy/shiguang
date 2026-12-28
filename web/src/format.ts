/** 时间 / 文案格式化的小工具（全站共用） */

/** 本地日期 key "YYYY-M-D"（按天分组用） */
export function dayKey(unixSec: number): string {
  const d = new Date(unixSec * 1000)
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`
}

/** "2026年12月14日 星期一" */
export function dayLabel(unixSec: number): string {
  const d = new Date(unixSec * 1000)
  const week = ['日', '一', '二', '三', '四', '五', '六'][d.getDay()]
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日 星期${week}`
}

/** "12月14日" */
export function formatMonthDay(dateStr: string): string {
  const parts = dateStr.split('-')
  if (parts.length < 3) return dateStr
  return `${Number(parts[1])}月${Number(parts[2])}日`
}

/** "2026年12月14日 14:30" */
export function formatDateTime(unixSec: number): string {
  const d = new Date(unixSec * 1000)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日 ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

/** 帖子卡片和详情里的"拍摄于 X 年 X 月"（跨月/跨年自动变成范围） */
export function formatTakenRange(from: number | null | undefined, to?: number | null): string {
  if (from == null) return ''
  const a = new Date(from * 1000)
  const b = to != null ? new Date(to * 1000) : a
  const ya = a.getFullYear()
  const yb = b.getFullYear()
  const ma = a.getMonth() + 1
  const mb = b.getMonth() + 1
  if (ya === yb && ma === mb) return `拍摄于 ${ya} 年 ${ma} 月`
  if (ya === yb) {
    const [m1, m2] = ma <= mb ? [ma, mb] : [mb, ma]
    return `拍摄于 ${ya} 年 ${m1} 月 – ${m2} 月`
  }
  return `拍摄于 ${ya} 年 ${ma} 月 – ${yb} 年 ${mb} 月`
}

/** 字节数 → 人类可读单位（B / KB / MB / GB），全站共用 */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`
}
