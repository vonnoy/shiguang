// Vitest 全局测试准备：
// - 注册 jest-dom 的 DOM 断言（toBeInTheDocument / toHaveAttribute 等）；
// - 每个测试结束后卸载 Testing Library 渲染的组件（未开启 vitest globals 时需要手动 cleanup）。
import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

afterEach(() => {
  cleanup()
})
