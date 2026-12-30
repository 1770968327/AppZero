import { chromium } from 'playwright-core'
import { mkdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'
await mkdir('.checks/screenshots', { recursive: true })
const file = pathToFileURL(resolve(process.argv[2] || 'docs/AppZero-重装核对表.html')).href
const executablePath = [
  process.env.BROWSER_PATH,
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
].find((p) => p && existsSync(p))
const browser = await chromium.launch({
  executablePath,
  headless: true,
  chromiumSandbox: true,
  args: ['--disable-background-networking'],
})
try {
  const page = await browser.newPage({ viewport: { width: 970, height: 1120 } })
  const external = []
  await page.route(/^https?:/, async (r) => {
    external.push(r.request().url())
    await r.abort()
  })
  await page.goto(file)
  const boxes = page.getByRole('checkbox')
  assert.equal(await boxes.count(), 11)
  await boxes.first().focus()
  await page.keyboard.press('Space')
  assert(await boxes.first().isChecked())
  await page.getByRole('textbox', { name: '保留的设备' }).fill('随身硬盘')
  await page.getByLabel('已验包数').fill('2')
  await page.getByLabel('还要处理的事项').fill('核对游戏云存档')
  await boxes.last().check()
  await boxes.last().blur()
  for (const [width, height, media] of [
    [970, 1100, 'screen'],
    [360, 740, 'screen'],
    [680, 1024, 'print'],
  ]) {
    await page.setViewportSize({ width, height })
    await page.emulateMedia({ media })
    const dimensions = await page.evaluate(() => [
      document.documentElement.scrollWidth,
      document.querySelector('main').getBoundingClientRect().height,
    ])
    console.log(media, dimensions)
    assert(dimensions[0] <= width)
    if (media === 'print') assert(dimensions[1] < 1024)
    await page.screenshot({ fullPage: true, path: resolve('.checks/screenshots', 'card-' + width + '.png') })
  }
  assert.deepEqual(external, [])
  assert.equal(await page.locator('script').count(), 0)
  await page.emulateMedia({ media: 'screen', colorScheme: 'dark', reducedMotion: 'reduce' })
  assert.equal(await page.locator('body').evaluate((el) => getComputedStyle(el).colorScheme), 'dark')
  assert(await boxes.first().isChecked())
  await boxes.nth(1).check()
  assert.equal(await page.evaluate(() => document.getAnimations().length), 0)
  await page.screenshot({ fullPage: true, path: resolve('.checks/screenshots', 'card-dark.png') })
  console.log('PASS offline checklist, keyboard, widths and A4 layout')
} finally {
  await browser.close()
}
