// E2E 冒烟用例（5 条）：首页加载 → 上传一张图片 → 详情 / 主题 / 搜索 → TV → 后台口令门。
//
// 刻意只覆盖「主流程能不能走通」，不做视觉断言；视觉回归由后续的截图对比用例承担。
// 用例按顺序共享同一个后端与数据库：上传用例在第二条，后面的详情/TV 依赖库里有 1 张媒体。
import { expect, test } from '@playwright/test'
import { FIXTURE_PNG } from './paths'

const PASSWORD = 'test-password-123'

test('首页可加载', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('.topbar__brand')).toBeVisible()
  await expect(page.locator('.timeline')).toBeVisible()
})

test('上传一张图片后出现在时间轴', async ({ page }) => {
  await page.goto('/upload')

  // 首次访问会看到上传口令门：填口令后进入上传区；已登录（Cookie）则直接看到上传区
  await expect(page.locator('.upload-auth, .upload-drop').first()).toBeVisible()
  if (await page.locator('.upload-auth').isVisible()) {
    await page.locator('.upload-auth input[type="password"]').fill(PASSWORD)
    await page.locator('.upload-auth button[type="submit"]').click()
  }
  await expect(page.locator('.upload-drop')).toBeVisible()
  // 上传页专属样式（upload-orbit.css）被打进 UploadPage 路由 chunk：只在该路由加载
  const uploadCss = await page.evaluate(() =>
    Array.from(document.querySelectorAll('link[rel="stylesheet"]'))
      .map((l) => (l as HTMLLinkElement).href)
      .filter((h) => h.includes('UploadPage')),
  )
  expect(uploadCss.length).toBeGreaterThan(0)

  // 主输入框是第一个 .upload-file-input（其余是文件夹 / 拍照 / 录像，都是隐藏 input）
  await page.locator('input.upload-file-input').first().setInputFiles(FIXTURE_PNG)
  const submit = page.locator('.upload-staging__submit')
  await expect(submit).toBeVisible()
  await submit.click()

  // 上传 → 服务端扫描入库 → 完成卡片（最长等 45 秒：包含缩略图生成与扫描收尾）
  await expect(page.locator('.upload-done')).toBeVisible({ timeout: 45_000 })
  await expect(page.locator('.upload-done__title')).toContainText('已添加')

  await page.goto('/')
  await expect(page.locator('.media-card').first()).toBeVisible()
})

test('媒体详情、主题切换与搜索面板', async ({ page }) => {
  await page.goto('/')
  const card = page.locator('.media-card').first()
  await expect(card).toBeVisible()

  // 主题切换：外观与显示 → 浅色 / 深色（写 html[data-theme]）
  await page.getByRole('button', { name: '外观与显示设置' }).click()
  await page.getByRole('button', { name: '浅色' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await page.getByRole('button', { name: '深色' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.keyboard.press('Escape')

  // 搜索面板：按 / 打开，Esc 关闭
  await page.keyboard.press('/')
  await expect(page.getByRole('dialog', { name: '搜索' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog', { name: '搜索' })).toBeHidden()

  // 点击卡片进入媒体详情
  await card.click()
  await expect(page).toHaveURL(/\/media\/\d+/)
  await expect(page.locator('.viewer__media').first()).toBeVisible()
})

test('客厅 TV 模式可加载', async ({ page }) => {
  await page.goto('/tv')
  await expect(page.locator('.tv')).toBeVisible()
  // 有 1 张媒体时应展示照片；没有媒体时显示提示态，但不应是错误态
  await expect(page.locator('.tv__media, .tv__state').first()).toBeVisible()
  await expect(page.locator('.state--error')).toHaveCount(0)
})

test('后台需要口令，验证后进入', async ({ page }) => {
  await page.goto('/admin')
  const input = page.getByPlaceholder('整理者口令')
  await expect(input).toBeVisible()
  await input.fill(PASSWORD)
  await page.getByRole('button', { name: '进入后台' }).click()
  await expect(page.locator('.admin-shell')).toBeVisible()
  // 后台专属样式（admin.css）被打进 Admin 懒加载 chunk：登录进入后才加载
  const adminCss = await page.evaluate(() =>
    Array.from(document.querySelectorAll('link[rel="stylesheet"]'))
      .map((l) => (l as HTMLLinkElement).href)
      .filter((h) => h.includes('Admin')),
  )
  expect(adminCss.length).toBeGreaterThan(0)
  // 并且确实生效：admin.css 给 .admin-shell 注入了主题变量
  const adBg = await page
    .locator('.admin-shell')
    .evaluate((el) => getComputedStyle(el).getPropertyValue('--ad-bg').trim())
  expect(adBg).not.toBe('')
})
