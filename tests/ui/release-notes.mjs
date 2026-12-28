import assert from 'node:assert/strict'
import { scenario } from '../support/browser.mjs'
import entries from '../../src/release-notes.json' with { type: 'json' }
import pkg from '../../package.json' with { type: 'json' }

const reduced = process.argv.includes('--reduce')
const small = process.argv.includes('--small')
const name = 'release-notes' + (small ? '-compact' : '')
await scenario(
  name,
  async ({ p, btn, click, settle, wait, shot }) => {
    await settle()
    assert.equal(await p.title(), 'AppZero · 轻卸')
    assert.equal(await p.locator('.logo-brand').getAttribute('title'), 'AppZero · 轻卸')
    assert.equal(await p.locator('.brand-word').innerText(), 'AppZero')
    await btn('退出轻卸').waitFor()
    const trigger = p.locator('button.version')
    const log = p.getByRole('dialog', { name: '更新日志' })
    const rows = log.locator('.release-row')
    const home = p.getByRole('heading', { name: '软件管理', exact: true, level: 1 })
    const seen = () => p.evaluate(() => localStorage.getItem('appzero:release-notes:seen'))
    const hidden = async () => {
      await p.locator('.release-log').waitFor({ state: 'detached' })
      assert.equal(await trigger.getAttribute('aria-expanded'), 'false')
    }
    const show = async () => {
      await trigger.click()
      await log.waitFor()
      await wait(370)
      assert.equal(await rows.first().getAttribute('aria-expanded'), 'true')
      assert.equal(await trigger.getAttribute('data-unread'), null)
      assert.equal(await seen(), pkg.version)
      assert(await home.isVisible())
    }
    const check = async () => {
      const issues = await log.evaluate((el) => {
        const rect = el.getBoundingClientRect()
        const collisions = []
        if (
          rect.left < 0 ||
          rect.top < 0 ||
          rect.right > innerWidth ||
          rect.bottom > document.querySelector('.version').getBoundingClientRect().top
        )
          collisions.push(rect.toJSON())
        for (const n of [
          el,
          ...el.querySelectorAll('.release-head,.release-history,.release-line,.release-fold,li'),
        ]) {
          if (n.scrollWidth > n.clientWidth + 1) collisions.push([n.className, n.scrollWidth, n.clientWidth])
        }
        const scroller = el.querySelector('.release-history').getBoundingClientRect()
        const expanded = el.querySelector('[aria-expanded=true]')?.getBoundingClientRect()
        if (expanded && (expanded.top < scroller.top - 1 || expanded.bottom > scroller.bottom + 1))
          collisions.push('expanded heading offscreen')
        return collisions
      })
      assert.deepEqual(issues, [])
    }
    assert.equal(entries[0].version, pkg.version)
    assert.equal(await trigger.getAttribute('data-unread'), 'true')
    await shot(name + '-unread')
    await show()
    await check()
    assert.deepEqual(
      await log.locator('.release-line strong').allTextContents(),
      entries.map((e) => 'v' + e.version),
    )
    assert.equal(await log.locator('.release-current').count(), 1)
    await p.mouse.move(670, 65)
    await shot(name + '-light')
    await click('切换为深色主题', log)
    await p.locator('html.dark').waitFor()
    await p.mouse.move(670, 65)
    await shot(name + '-dark')
    for (const id of ['0.10.0', '0.9.1', '0.9.0', pkg.version]) {
      const target = rows.filter({ hasText: 'v' + id })
      await target.click()
      await wait(610)
      assert.equal(await target.getAttribute('aria-expanded'), 'true')
      assert.equal(await log.locator('[aria-expanded=true]').count(), 1)
      assert.equal(
        await log.locator('.release-fold[aria-hidden=false] li').count(),
        entries.find((e) => e.version === id).items.length,
      )
      await check()
      if (id === '0.10.0') await shot(name + '-history')
    }
    await p.keyboard.press('Escape')
    await hidden()
    assert(await trigger.evaluate((el) => el === document.activeElement))
    await show()
    await click('关闭更新日志', log)
    await hidden()
    await show()
    await trigger.click()
    await hidden()
    await show()
    await btn('偏好设置').click()
    await hidden()
    await p.getByRole('heading', { name: '偏好设置', level: 1 }).waitFor()
    await p.reload()
    await trigger.waitFor()
    assert.equal(await trigger.getAttribute('data-unread'), null)
    await p.evaluate(() => localStorage.setItem('appzero:release-notes:seen', '0.10.0'))
    await p.reload()
    await trigger.waitFor()
    assert.equal(await trigger.getAttribute('data-unread'), 'true')
    await trigger.focus()
    await p.keyboard.press('Enter')
    await log.waitFor()
    await p.keyboard.press('Escape')
    await hidden()
  },
  {
    motion: !reduced,
    viewport: small ? { width: 850, height: 480 } : undefined,
    nativeScrollbars: true,
    redactPaths: true,
  },
)
