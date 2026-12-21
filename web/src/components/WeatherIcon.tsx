import type { Weather } from '../weather'

interface Props {
  weather: Weather
  size?: number
  className?: string
}

/** 八种天气皮肤的统一线性图标（首页天气切换器与 TV 模式共用）。 */
export function WeatherIcon({ weather, size = 16, className }: Props) {
  const p = {
    className,
    viewBox: '0 0 24 24',
    width: size,
    height: size,
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.8,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
    'aria-hidden': true,
  }
  switch (weather) {
    case 'sunny':
      return (
        <svg {...p}>
          <circle cx="12" cy="12" r="4" />
          <path d="M12 2.5v2.2M12 19.3v2.2M2.5 12h2.2M19.3 12h2.2M5.3 5.3l1.55 1.55M17.15 17.15l1.55 1.55M18.7 5.3l-1.55 1.55M6.85 17.15L5.3 18.7" />
        </svg>
      )
    case 'cloudy':
      return (
        <svg {...p}>
          <path d="M7 18h10.2a3.8 3.8 0 0 0 .4-7.58A5.6 5.6 0 0 0 6.9 9.6 4.3 4.3 0 0 0 7 18z" />
        </svg>
      )
    case 'rainy':
      return (
        <svg {...p}>
          <path d="M7 14.5h10.2a3.6 3.6 0 0 0 .4-7.18A5.3 5.3 0 0 0 7.1 6.4 4.1 4.1 0 0 0 7 14.5z" />
          <path d="M8.5 17.5l-1 2.6M12.5 17.5l-1 2.6M16.5 17.5l-1 2.6" />
        </svg>
      )
    case 'snowy':
      return (
        <svg {...p}>
          <path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9M9.6 4.6L12 6.6l2.4-2M9.6 19.4L12 17.4l2.4 2" />
        </svg>
      )
    case 'thunder':
      return (
        <svg {...p}>
          <path d="M7 14.5h10.2a3.6 3.6 0 0 0 .4-7.18A5.3 5.3 0 0 0 7.1 6.4 4.1 4.1 0 0 0 7 14.5z" />
          <path d="M13 14.5l-2.5 4h3l-1.6 3.5" />
        </svg>
      )
    case 'foggy':
      return (
        <svg {...p}>
          <path d="M4 8.5h16M6 12.5h12M4 16.5h16M8 20.2h8" />
          <circle cx="8" cy="4.2" r="1.6" />
        </svg>
      )
    case 'sunset':
      return (
        <svg {...p}>
          <path d="M5 17h14M7 20h10" />
          <path d="M8 17a4 4 0 0 1 8 0" />
          <path d="M12 5v3M4.8 8.2l2 2M19.2 8.2l-2 2M2.5 13.5H5M19 13.5h2.5" />
        </svg>
      )
    case 'starry':
      return (
        <svg {...p} strokeWidth={1.7}>
          <path d="M19.5 14.5A7.6 7.6 0 0 1 9.5 4.6a7.7 7.7 0 1 0 10 9.9z" />
          <path d="M16.5 4v2.4M15.3 5.2h2.4M20 8.8v1.6M19.2 9.6h1.6" />
        </svg>
      )
  }
}
