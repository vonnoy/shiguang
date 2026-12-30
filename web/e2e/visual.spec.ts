// 视觉回归基线：7 张确定性截图对比（首页深/浅、媒体详情、TV、上传、后台、移动端首页）。
//
// 确定性处理：
// - 浏览器时区固定 UTC（playwright.config.ts），日期时间通过 page.clock 固定；
// - Math.random 固定为常数 0.42（首页语录初始文案与中英文分支都可预测）；
// - 拦截外部请求：一言 / DummyJSON 语录、Open-Meteo 天气，返回固定内容；
// - 手动天气固定为 sunny（关闭自动天气），不依赖定位权限 / 安全上下文差异；
// - 夹具 PNG 带固定 EXIF 拍摄时间（2099-12-31，见 fixture.mjs），分组日期跨天不变且不会进入「那年今日」；
// - 首页 URL 显式带 ?daypart=night，避免时段皮肤随运行时刻变化；
// - toHaveScreenshot 使用 animations: 'disabled'，并在截图前等待字体 / 图片 / 网络稳定。
//
// 基线按 Playwright 默认规则带平台后缀：仓库只提交 -linux（CI ubuntu 对比），
// 本地 Windows 首次运行会生成 -win32（已 gitignore，不会提交）。
import { readFileSync } from 'node:fs'
import { type APIRequestContext, expect, type Page, test } from '@playwright/test'
import { FIXTURE_PNG } from './paths'

const PASSWORD = 'test-password-123'
/** 固定时刻：UTC 2026-06-15 20:30（周一），TV 时钟显示 20:30 */
const FIXED_TIME = new Date('2026-06-15T20:30:00Z')
const QUOTE = '把平凡的日子，慢慢过成一首温柔的小诗。'
const QUOTE_FROM = '拾光E2E'
/** 截图对比容忍度：不同 Chromium 小版本间的抗锯齿差异 */
const SCREENSHOT_OPTS = { animations: 'disabled' as const, maxDiffPixelRatio: 0.01 }

/** 桌面视口 */
test.use({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 })

/** 确保库里有且只有一张夹具媒体（冒烟已上传则复用；单独运行本文件时通过 API 上传）。返回媒体 id。 */
async function ensureFixtureMedia(request: APIRequestContext): Promise<number> {
  const pick = async () => {
    const res = await request.get('/api/media?limit=1')
    const body = (await res.json()) as { data?: { items?: { id: number }[] } }
    return body.data?.items?.[0]?.id ?? null
  }
  const existing = await pick()
  if (existing !== null) return existing

  const upload = await request.post('/api/upload', {
    headers: { 'x-upload-password': PASSWORD },
    multipart: {
      file: { name: 'fixture.png', mimeType: 'image/png', buffer: readFileSync(FIXTURE_PNG) },
    },
  })
  expect(upload.ok()).toBeTruthy()

  // 上传完成会异步触发扫描入库：轮询直到时间轴能查到
  for (let i = 0; i < 100; i++) {
    const id = await pick()
    if (id !== null) return id
    await new Promise((resolve) => setTimeout(resolve, 200))
  }
  throw new Error('夹具媒体在扫描后仍未出现在 /api/media')
}

/** 给当前 page 注入确定性环境：固定时钟 / 随机数、拦截外部请求、模拟定位权限 */
async function prepare(page: Page) {
  await page.addInitScript(() => {
    Math.random = () => 0.42
    // 固定手动天气（关闭自动天气 / 不依赖定位权限）：TV 始终显示「晴」，与是否安全上下文无关
    try {
      localStorage.setItem('shiguang.weather.auto', '0')
      localStorage.setItem('shiguang.weather', 'sunny')
    } catch {
      // 忽略隐私模式等场景
    }
  })
  // setFixedTime 只冻结 Date / Date.now，不接管定时器与动画
  await page.clock.setFixedTime(FIXED_TIME)
  await page.route('https://v1.hitokoto.cn/**', (route) =>
    route.fulfill({ json: { hitokoto: QUOTE, from: QUOTE_FROM, from_who: '' } }),
  )
  await page.route('https://dummyjson.com/**', (route) =>
    route.fulfill({ json: { quote: QUOTE, author: QUOTE_FROM } }),
  )
  await page.route('https://api.open-meteo.com/**', (route) =>
    route.fulfill({ json: { current_weather: { weathercode: 0, temperature: 24, is_day: 1 } } }),
  )
}

/** 等待网络、字体、页面内 <img> 加载稳定，并留一点时间给入场动画落定 */
async function settle(page: Page, extraMs = 400) {
  await page.waitForLoadState('networkidle')
  await page.evaluate(async () => {
    await document.fonts.ready
    await Promise.all(
      Array.from(document.images).map((img) =>
        img.complete
          ? Promise.resolve()
          : new Promise<void>((resolve) => {
              img.onload = img.onerror = () => resolve()
            }),
      ),
    )
  })
  await page.waitForTimeout(extraMs)
}

/**
 * 回归断言：虚拟列表测量首页区块高度后，内部滚动容器必须仍停在顶部。
 * 曾出现的 bug：TanStack Virtual 的 resizeItem 把首页行高度变化误判为「整行在视口上方」
 * 而调用 applyScrollAdjustment 把 .timeline__scroll 滚到底部（见 Timeline.tsx 里的
 * shouldAdjustScrollPositionOnItemSizeChange）。
 */
async function expectTimelineAtTop(page: Page) {
  await expect
    .poll(() =>
      page.evaluate(() => {
        const el = document.querySelector('.timeline__scroll')
        return el instanceof HTMLElement ? el.scrollTop : -1
      }),
    )
    .toBe(0)
}

test.beforeAll(async ({ request }) => {
  await ensureFixtureMedia(request)
})

test('视觉回归：首页（深色）', async ({ page }) => {
  await prepare(page)
  await page.goto('/?theme=dark&daypart=night')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect(page.locator('.home-quote__text')).toContainText(QUOTE)
  await expect(page.locator('.home-quote')).not.toHaveClass(/is-loading/)
  await expect(page.locator('.tv-hero')).toBeVisible()
  await settle(page)
  await expectTimelineAtTop(page)
  await expect(page).toHaveScreenshot('home-dark.png', {
    ...SCREENSHOT_OPTS,
    fullPage: true,
    // 新入库横幅的「来自 uploads/YYYY-MM-DD」随真实日期变化，只比对版式不比对文案
    mask: [page.locator('.ingest-banner__text')],
  })
})

test('视觉回归：首页（浅色）', async ({ page }) => {
  await prepare(page)
  await page.goto('/?theme=light&daypart=day')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await expect(page.locator('.home-quote__text')).toContainText(QUOTE)
  await expect(page.locator('.home-quote')).not.toHaveClass(/is-loading/)
  await expect(page.locator('.tv-hero')).toBeVisible()
  await settle(page)
  await expectTimelineAtTop(page)
  await expect(page).toHaveScreenshot('home-light.png', {
    ...SCREENSHOT_OPTS,
    fullPage: true,
    mask: [page.locator('.ingest-banner__text')],
  })
})

test('视觉回归：媒体详情', async ({ page, request }) => {
  const id = await ensureFixtureMedia(request)
  await prepare(page)
  await page.goto(`/media/${id}`)
  await expect(page.locator('.viewer__media').first()).toBeVisible()
  await settle(page, 900)
  await expect(page).toHaveScreenshot('media-detail.png', SCREENSHOT_OPTS)
})

test('视觉回归：客厅 TV 模式', async ({ page }) => {
  await prepare(page)
  await page.goto('/tv')
  await expect(page.locator('.tv__media').first()).toBeVisible()
  // 等电视背景淡入（1.1s）、幻灯片缩放（1.5s）与天气请求落定
  await settle(page, 2200)
  await expect(page).toHaveScreenshot('tv.png', SCREENSHOT_OPTS)
})

test('视觉回归：上传页（已登录空态）', async ({ page }) => {
  await prepare(page)
  await page.goto('/upload')
  await expect(page.locator('.upload-auth, .upload-drop').first()).toBeVisible()
  if (await page.locator('.upload-auth').isVisible()) {
    await page.locator('.upload-auth input[type="password"]').fill(PASSWORD)
    await page.locator('.upload-auth button[type="submit"]').click()
  }
  await expect(page.locator('.upload-drop')).toBeVisible()
  await settle(page)
  await expect(page).toHaveScreenshot('upload.png', {
    ...SCREENSHOT_OPTS,
    fullPage: true,
  })
})

test('视觉回归：整理后台（待整理队列）', async ({ page }) => {
  await prepare(page)
  await page.goto('/admin')
  await page.getByPlaceholder('整理者口令').fill(PASSWORD)
  await page.getByRole('button', { name: '进入后台' }).click()
  await expect(page.locator('.admin-shell')).toBeVisible()
  // 等待队列加载完成（加载中 → 按天分组的队列）
  await expect(page.locator('.queue-day').first()).toBeVisible()
  await settle(page, 600)
  await expect(page).toHaveScreenshot('admin-queue.png', {
    ...SCREENSHOT_OPTS,
    fullPage: true,
  })
})

test.describe('移动端 390×844', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true })

  test('视觉回归：移动端首页（深色）', async ({ page }) => {
    await prepare(page)
    await page.goto('/?theme=dark&daypart=night')
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
    await expect(page.locator('.home-quote__text')).toContainText(QUOTE)
    await expect(page.locator('.tv-hero')).toBeVisible()
    await settle(page)
    await expectTimelineAtTop(page)
    await expect(page).toHaveScreenshot('home-mobile-dark.png', {
      ...SCREENSHOT_OPTS,
      fullPage: true,
      mask: [page.locator('.ingest-banner__text')],
    })
  })
})
