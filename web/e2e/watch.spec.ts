// 一起看（同步放映）端到端用例：真实后端 + 真实 WebSocket。
//
// 流程：TV 页面创建房间 → 读取邀请链接（含控制密钥）→ 手机以遥控器身份加入 →
// 遥控切下一张 / 暂停 / 恢复 → 电视与手机状态同步；第二个手机只带房间码加入成为跟看端，
// 晚加入直接看到当前条目；恢复播放后等待服务端时间线自动翻页，两端一起切回下一张。
//
// 用例依赖至少 2 张媒体：冒烟上传过 1 张时只补 1 张（variant=1）；单独运行时自动补齐两张。
import { type APIRequestContext, expect, test } from '@playwright/test'
import { buildFixturePng } from './fixture.mjs'

const PASSWORD = 'test-password-123'

async function mediaCount(request: APIRequestContext): Promise<number> {
  const res = await request.get('/api/media?limit=200')
  const body = (await res.json()) as { data?: { items?: unknown[] } }
  return body.data?.items?.length ?? 0
}

/** 确保库里有至少 2 张媒体（夹具 variant 0 与 variant 1 内容不同，不会命中重复） */
async function ensureTwoMedia(request: APIRequestContext) {
  for (const variant of [1, 0]) {
    if ((await mediaCount(request)) >= 2) return
    const upload = await request.post('/api/upload', {
      headers: { 'x-upload-password': PASSWORD },
      multipart: {
        file: {
          name: `fixture-${variant}.png`,
          mimeType: 'image/png',
          buffer: Buffer.from(buildFixturePng(variant)),
        },
      },
    })
    expect(upload.ok()).toBeTruthy()
    for (let i = 0; i < 100; i++) {
      await new Promise((resolve) => setTimeout(resolve, 200))
      if ((await mediaCount(request)) >= 2) return
      // 轮到下一个 variant 再传一次（避免第一张已存在导致重复）
      if (i === 30) break
    }
  }
  expect(await mediaCount(request)).toBeGreaterThanOrEqual(2)
}

test.beforeAll(async ({ request }) => {
  await ensureTwoMedia(request)
})

test('一起看：TV 创建房间，手机遥控与跟看端实时同步', async ({ page: tv, browser, request }) => {
  await ensureTwoMedia(request)

  // 1) TV 打开客厅模式，点「一起看」创建房间
  await tv.goto('/tv')
  await expect(tv.locator('.tv__count')).toHaveText('1 / 2')
  await expect(tv.locator('.tv__media, .tv__state').first()).toBeVisible()
  // 移动鼠标唤出控制栏再点按钮（控制栏会自动隐藏）
  await tv.mouse.move(640, 420)
  await tv.getByRole('button', { name: '一起看（同步放映）' }).click()

  // 2) 邀请面板：6 位房间码 + 二维码 + 遥控链接（#k=控制密钥）
  const panel = tv.locator('.tv-room-panel')
  await expect(panel).toBeVisible()
  await expect(panel.locator('.tv-room-panel__qr img')).toBeVisible()
  const code = (await panel.locator('.tv-room-panel__code').innerText()).trim()
  expect(code).toMatch(/^\d{6}$/)
  const inviteUrl = await panel.locator('.watch-invite-url').inputValue()
  const invite = new URL(inviteUrl)
  expect(invite.pathname).toBe(`/watch/${code}`)
  const controlKey = new URLSearchParams(invite.hash.replace(/^#/, '')).get('k')
  expect(controlKey && controlKey.length).toBeGreaterThanOrEqual(32)

  const base = new URL(tv.url()).origin
  try {
    // 3) 手机扫码（带 #k= 控制密钥）→ 遥控器身份
    const controllerCtx = await browser.newContext({
      viewport: { width: 390, height: 844 },
      baseURL: base,
    })
    const phone = await controllerCtx.newPage()
    await phone.goto(invite.pathname + invite.hash)
    await expect(phone.locator('.watch-role')).toHaveText('遥控器')
    await expect(phone.locator('.watch-status')).toHaveText('已连接')
    await expect(phone.locator('.watch-meta')).toContainText('1 / 2')

    // 4) 遥控下一张 → 手机与电视都切到 2 / 2
    await phone.getByRole('button', { name: '下一张' }).click()
    await expect(phone.locator('.watch-meta')).toContainText('2 / 2')
    await expect(tv.locator('.tv__count')).toHaveText('2 / 2')

    // 5) 遥控暂停 → 手机按钮变为「播放」，电视出现暂停标识
    await phone.getByRole('button', { name: '暂停' }).click()
    await expect(phone.getByRole('button', { name: '播放' })).toBeVisible()
    await expect(tv.locator('.tv__paused')).toBeVisible()

    // 6) 跟看端：只带房间码打开 → 无控制权、按钮禁用，晚加入直接看到当前条目 2 / 2
    const followerCtx = await browser.newContext({
      viewport: { width: 390, height: 844 },
      baseURL: base,
    })
    const follower = await followerCtx.newPage()
    await follower.goto(`/watch/${code}`)
    await expect(follower.locator('.watch-role')).toHaveText('跟看')
    await expect(follower.locator('.watch-status')).toHaveText('已连接')
    await expect(follower.locator('.watch-meta')).toContainText('2 / 2')
    await expect(follower.getByRole('button', { name: '下一张' })).toBeDisabled()
    await expect(follower.locator('.watch-hint')).toContainText('跟看中')

    // 7) 恢复播放：暂停标识消失；约 8 秒后服务端时间线自动翻到下一张，三端一致回到 1 / 2
    await phone.getByRole('button', { name: '播放' }).click()
    await expect(tv.locator('.tv__paused')).toHaveCount(0)
    await expect(phone.locator('.watch-meta')).toContainText('1 / 2', { timeout: 12_000 })
    await expect(tv.locator('.tv__count')).toHaveText('1 / 2')
    await expect(follower.locator('.watch-meta')).toContainText('1 / 2')

    await followerCtx.close()
    await controllerCtx.close()
  } finally {
    // 结束房间，避免影响同进程内后续用例
    if (await panel.isVisible()) {
      await panel.getByRole('button', { name: '结束一起看' }).click()
    }
  }
})
