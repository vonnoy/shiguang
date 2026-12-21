/**
 * Apple TV 式的"环境背景"——把当前内容的缩略图放大模糊铺满底层，
 * 让详情页 / 合集页 / 帖子页像 tvOS 的详情界面一样有氛围，而不是纯黑网页。
 */
export function AmbientBackdrop({ src }: { src: string | null | undefined }) {
  if (!src) return null
  return (
    <div className="ambient" aria-hidden="true">
      <div className="ambient__img" style={{ backgroundImage: `url(${src})` }} />
      <div className="ambient__veil" />
    </div>
  )
}
