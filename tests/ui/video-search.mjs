// Exercise the real native worker with only an ephemeral, isolated home directory.
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { scenario } from '../support/browser.mjs'

const reduced = process.argv.includes('--reduce')
await scenario(
  'video-search',
  async ({ p, call, info, click, navigate, btn, wait, shot, close, menu }) => {
    p.setDefaultTimeout(22000)
    assert.match(info.root, /\\AppZeroLab-[a-f0-9]{32}$/)
    const root = join(info.root, 'User', 'Videos', '测试录像')
    await mkdir(root, { recursive: true })
    const clip = process.env.APPZERO_VIDEO_TEST
      ? await readFile(process.env.APPZERO_VIDEO_TEST)
      : Buffer.from('partial')
    // Tiny placeholder files must keep the worker busy through the first progress update and pause.
    const count = process.env.APPZERO_VIDEO_TEST ? 1600 : 6400
    for (let base = 0; base < count; base += 40)
      await Promise.all(
        Array.from({ length: 40 }, (_, n) =>
          writeFile(join(root, '屏幕录制 ' + String(n + base).padStart(4, '0') + '.mp4'), clip),
        ),
      )
    const list = async () => (await call({ op: 'videoList' })).catalog
    const status = () => call({ op: 'videoScanStatus' })
    const dialog = p.locator('.vs-dialog')
    const card = p.locator('.vs-card')
    const bar = p.locator('.vs-bar')
    await navigate('视频管理')
    await click('智能扫描')
    await dialog.waitFor()
    await shot('vs-dialog')
    await click('转入后台', dialog)
    await dialog.waitFor({ state: 'hidden' })
    await p.locator('.vm-ident').first().waitFor()
    await click('暂停查找', card)
    await btn('继续查找', card).waitFor()
    const paused = await status()
    assert.equal(paused.state, 'paused')
    assert(paused.found > 0 && paused.found < count)
    assert.equal((await list()).items.length, paused.found)
    assert.equal(await btn('收纳预览').isDisabled(), true)
    await p.mouse.move(600, 15)
    await shot('vs-list')
    const search = p.getByPlaceholder('搜索视频、账号或标签')
    await search.fill('0000')
    await click('查看 屏幕录制 0000.mp4')
    await close()
    await search.fill('')
    const checks = []
    for (const [width, height] of [
      [850, 480],
      [850, 695],
      [944, 695],
      [981, 720],
      [1101, 700],
      [1192, 764],
    ]) {
      await p.setViewportSize({ width, height })
      await wait(100)
      const issues = await p.evaluate(() =>
        [
          ...document.querySelectorAll(
            '.sidebar nav,.vs-card,.vs-counts,.vs-buttons,.vs-more,.vs-bar,.vs-expand,.vm-bar,.vm-grid,.vs-caption',
          ),
        ]
          .filter((el) => el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1)
          .map((el) => [el.className, el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight]),
      )
      if (issues.length) checks.push({ width, height, issues })
      if (height === 480) await shot('vs-compact')
    }
    await click('切换深色')
    await shot('vs-dark')
    await navigate('软件管理')
    assert.equal((await status()).examined, paused.examined)
    await click('查看查找进度', card)
    await dialog.waitFor()
    await p.keyboard.press('Escape')
    await dialog.waitFor({ state: 'hidden' })
    await click('继续查找', card)
    await btn('暂停查找', card).waitFor()
    await shot('vs-other')
    assert((await status()).examined > paused.examined)
    await click('停止并保留', card)
    await p.locator('.vs-done').waitFor()
    const stopped = await status()
    assert.equal(stopped.state, 'stopped')
    assert(stopped.found >= paused.found && stopped.found < count)
    assert.equal((await list()).items.length, stopped.found)
    await navigate('视频管理')
    await btn('继续上次扫描', bar).waitFor()
    await p.locator('.drop-zone').waitFor()
    await shot('vs-saved')
    const progress = (await list()).resume
    await click('扫描范围')
    await click('保存并立即扫描')
    const prompt = p.getByRole('alertdialog')
    await btn('保存并重新扫描', prompt).waitFor()
    await click('取消', prompt)
    await prompt.waitFor({ state: 'hidden' })
    await close()
    assert.deepEqual((await list()).resume, progress)
    assert.equal((await status()).id, stopped.id)
    const scroller = p.locator('.vm-table .vlist')
    const visibleTop = () =>
      scroller.evaluate(
        (el) =>
          Array.from(el.querySelectorAll('.app-row'))
            .find((row) => row.getBoundingClientRect().bottom > el.getBoundingClientRect().top + 1)
            ?.querySelector('.vm-ident b')?.textContent,
      )
    await scroller.evaluate((el) => {
      el.scrollTop = 1548
    })
    await wait(150)
    const before = await visibleTop()
    assert(before)
    await click('继续上次扫描', bar)
    await click('最小化到侧栏', dialog)
    await p.locator('.vs-bar').waitFor({ state: 'hidden', timeout: 40000 })
    await p.locator('.vm-ident').first().waitFor()
    const done = await list()
    assert.equal(done.items.length, count)
    assert.equal(done.resume, null)
    assert.equal(new Set(done.items.map((x) => x.id)).size, count)
    assert.equal(done.incremental, true)
    await wait(350)
    assert.equal(await visibleTop(), before)
    await scroller.evaluate((el) => {
      el.scrollTop = 0
    })
    await writeFile(join(root, '新录制.mp4'), clip)
    await p.keyboard.press('F5')
    await dialog.waitFor()
    await click('转入后台', dialog)
    await bar.waitFor({ state: 'hidden', timeout: 40000 })
    await btn('查看 新录制.mp4').waitFor()
    const updated = await list()
    assert.equal(updated.items.length, count + 1)
    assert.equal(updated.updated, 1)
    await click('扫描视频')
    await menu('指定目录')
    await p.locator('.vm-options').waitFor()
    await close()
    console.log('video search checks', {
      paused: paused.found,
      stopped: stopped.found,
      resumed: done.items.length,
      incremental: updated.updated,
    })
    assert.deepEqual(checks, [])
  },
  { motion: !reduced, redactPaths: true, nativeScrollbars: true },
)
