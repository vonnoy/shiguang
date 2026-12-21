/** 拾光品牌标记：星轨光圈 × 胶片星芒（线性 SVG，随 currentColor 自适应深浅主题）。 */
export function BrandMark({ size = 24, className = '' }: { size?: number; className?: string }) {
  return (
    <svg
      className={`brand-mark ${className}`}
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
    >
      <circle cx="16" cy="16" r="11.2" stroke="currentColor" strokeWidth="1.6" opacity="0.55" />
      <path
        d="M16 4.8a11.2 11.2 0 0 1 10.9 8.4"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <circle cx="16" cy="16" r="6.4" stroke="currentColor" strokeWidth="1.4" opacity="0.85" />
      <path
        d="M16 10.2c.55 2.9 1.8 4.2 4.9 4.9-3.1.7-4.35 2-4.9 4.9-.55-2.9-1.8-4.2-4.9-4.9 3.1-.7 4.35-2 4.9-4.9z"
        fill="currentColor"
      />
      <circle cx="24.4" cy="7.2" r="1.1" fill="currentColor" />
    </svg>
  )
}
