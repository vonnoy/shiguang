/**
 * 合集页（普通合集 / 自动合集）详情尚未就绪时的加载 / 错误占位。
 * error 非空显示错误，否则显示「加载中…」。
 */
export function CollectionPlaceholder({ error }: { error: string | null }) {
  if (error) {
    return <div className="state state--error">加载失败：{error}</div>
  }
  return <div className="state">加载中…</div>
}
