import assert from 'node:assert/strict'
import { scenario } from '../support/browser.mjs'

// Exercise the production renderer with the isolated driver. Do not depend on
// screenshot timing, the machine's refresh rate, or the user's motion setting.
await scenario(
  'shell-motion',
  async ({ p, btn, click, navigate, settle, wait, ops }) => {
    await p.addInitScript(() => {
      window.effects = { arrival: false, particles: 0, mirrors: 0 }
      new MutationObserver((changes) => {
        window.effects.arrival ||= !!document.querySelector('.brand-sky .liquid-mark.intro')
        window.effects.particles = Math.max(
          window.effects.particles,
          document.querySelectorAll('.notice-particles i').length,
        )
        for (const change of changes) {
          if (change.attributeName === 'data-app-mirror' && change.oldValue === null) window.effects.mirrors++
        }
      }).observe(document, {
        subtree: true,
        childList: true,
        attributeOldValue: true,
        attributeFilter: ['data-app-mirror'],
      })
    })
    const effects = () => p.evaluate(() => window.effects)
    const theme = async (dark) => {
      await p.waitForFunction((want) => document.documentElement.classList.contains('dark') === want, dark)
      await p.locator('[data-app-mirror],.az-facet').first().waitFor({ state: 'detached' })
      assert.equal(
        await p.evaluate(() => document.documentElement.style.getPropertyValue('--mirror-origin')),
        '',
      )
    }
    await p.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' })
    await p.reload()
    await btn('查看 Prism Studio').waitFor()
    await p.locator('.logo-brand[data-arriving]').waitFor({ state: 'detached' })
    assert((await effects()).arrival, 'Missing liquid startup mark')
    assert(
      !ops.some((op) => ['gameList', 'videoList', 'startup', 'history', 'vault'].includes(op)),
      'Idle imports must not start a hidden page or request its data',
    )

    await btn('Prism Studio 更多操作').focus()
    await p.keyboard.press('Enter')
    await p.getByRole('menuitem').first().waitFor()
    await p.keyboard.press('Alt+2')
    await p.keyboard.press('Enter')
    await settle()
    assert.equal(await p.locator('[role=menu],[role=dialog]').count(), 0)
    assert.equal(await p.locator('.page:not([inert])').getAttribute('data-page'), 'discover')
    await p.keyboard.press('Tab')
    assert.equal(await p.evaluate(() => document.activeElement?.closest('.page')?.dataset.page), 'discover')

    // Both pages stay at their final geometry throughout a sidebar change.
    // Sample a warm view so cold module loads don't mask the short crossfade.
    const fade = await p.locator('#nav-library').evaluate(async (button) => {
      const area = document.querySelector('.page-area')
      const faded = new Set()
      button.click()
      const deadline = performance.now() + 1500
      do {
        await new Promise(requestAnimationFrame)
        const pages = [...area.querySelectorAll('.page')]
        for (const node of [area, ...pages]) {
          const s = getComputedStyle(node)
          for (const prop of ['transform', 'translate', 'rotate', 'scale', 'perspective']) {
            if (s[prop] !== 'none') throw Error(`Unexpected page ${prop}: ${s[prop]}`)
          }
          if (node !== area && +s.opacity > 0 && +s.opacity < 1) faded.add(node.dataset.page)
        }
        if (
          pages.length === 1 &&
          pages[0].dataset.page === 'library' &&
          getComputedStyle(pages[0]).opacity === '1'
        )
          return [...faded].sort()
      } while (performance.now() < deadline)
      throw Error('Sidebar crossfade did not finish')
    })
    assert.deepEqual(fade, ['discover', 'library'])

    // Navigate back before the exiting layers are gone, including a lazy module.
    for (const key of ['Alt+2', 'Alt+1', 'Alt+4', 'Alt+2', 'Alt+1']) {
      await p.keyboard.press(key)
      await p.evaluate(() => new Promise(requestAnimationFrame))
      assert((await p.locator('.page').count()) <= 2, 'Only the active and last outgoing page may remain')
      assert.equal(await p.locator('.page:not([inert])').count(), 1)
    }
    // All exiting content is inert immediately. The last spring may outlive
    // the page fade by several frames when a module finishes loading.
    assert.equal(await p.locator('.page:not([inert])').count(), 1)
    assert.equal(await p.locator('.page:not([inert])').getAttribute('data-page'), 'library')
    await p.locator('.page[inert]').first().waitFor({ state: 'detached', timeout: 1200 })
    await btn('批量操作').click()
    const pick = (name) => p.getByRole('checkbox', { name: '选择 ' + name, exact: true })
    await pick('Maple Reader').click()
    await click('按应用名称排序')
    await pick('Nova Audio').click({ modifiers: ['Shift'] })
    assert.equal(await p.locator('.batch-bar b').textContent(), '2', 'Range anchor should follow the app')
    await p.keyboard.press('Escape')

    await p.evaluate(() => {
      const request = window.sendToLab
      const gate = new Promise((resolve) => {
        window.finishRead = resolve
      })
      window.sendToLab = async (input) => {
        if (input.op === 'inventory') await gate
        return request(input)
      }
    })
    await p.keyboard.press('F5')
    await p.locator('.activity-read').waitFor()
    assert(
      await p.locator('.activity-read').evaluate((el) => {
        const box = el.getBoundingClientRect()
        return document
          .elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)
          ?.hasAttribute('data-tauri-drag-region')
      }),
      'A passive activity must leave the titlebar draggable',
    )
    await p.evaluate(() => window.finishRead())
    await p.locator('.toast').waitFor()
    const notice = await p.locator('.toast').boundingBox()
    const controls = await btn('从运行窗口定位软件').boundingBox()
    assert(notice.x + notice.width < controls.x && notice.y < 38)
    await click('关闭通知')
    await p.locator('.toast').waitFor({ state: 'detached' })
    assert((await effects()).particles > 0)

    const supported = await p.evaluate(() => typeof document.startViewTransition === 'function')
    await click('切换深色')
    await theme(true)
    assert.equal((await effects()).mirrors, Number(supported))
    // Re-enter synchronously, even before the first snapshot callback runs.
    await btn('切换浅色').evaluate((button) => {
      button.click()
      button.click()
    })
    await theme(true)
    await p.evaluate(() => {
      document.startViewTransition = undefined
    })
    const count = (await effects()).mirrors
    await click('切换浅色')
    await theme(false)
    assert.equal((await effects()).mirrors, count)
    await p.evaluate(() => {
      delete document.startViewTransition
    })

    await p.emulateMedia({ reducedMotion: 'reduce' })
    await p.evaluate(() => {
      window.effects.particles = 0
    })
    await click('切换深色')
    await theme(true)
    await p.keyboard.press('F5')
    await click('关闭通知')
    await p.locator('.toast').waitFor({ state: 'detached' })
    assert.equal((await effects()).particles, 0)
    assert.equal((await effects()).mirrors, count)
    await navigate('偏好设置')
    await p.emulateMedia({ reducedMotion: 'no-preference' })
    const toggle = p.getByRole('switch', { name: '界面动效' })
    await toggle.click()
    await p.locator('html.motion-off').waitFor()
    await click('切换浅色')
    await theme(false)
    await wait(340)
    assert.equal((await effects()).mirrors, count)
    assert.deepEqual(
      await p.evaluate(() =>
        document
          .getAnimations()
          .filter((a) => a.playState === 'running' && a.effect.getTiming().duration > 1)
          .map((a) => a.animationName ?? a.effect.target.tagName),
      ),
      [],
    )
    await toggle.click()
    await click('切换深色')
    if (supported) {
      await p.locator('html[data-app-mirror="running"]').waitFor()
      await toggle.evaluate((control) => control.click())
      await p.evaluate(
        () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
      )
      assert.equal(await p.locator('[data-app-mirror],.az-facet').count(), 0)
    }
    await theme(true)
    assert.equal((await effects()).mirrors, count + Number(supported))

    // A slow window lookup must not cover a more recent choice.
    await navigate('软件管理')
    await p.evaluate(() => {
      const request = window.sendToLab
      const gate = new Promise((resolve) => {
        window.resumeLookup = resolve
      })
      window.sendToLab = async (input) => {
        if (input.op !== 'windows') return request(input)
        if (window.lookup) throw Error('无法定位文件 ' + '较长的测试路径 '.repeat(180))
        window.lookup = gate.then(() => request(input))
        return window.lookup
      }
    })
    await p.keyboard.press('Control+l')
    await click('查看 Prism Studio')
    await p.getByRole('dialog').waitFor()
    await p.evaluate(() => {
      window.resumeLookup()
      return window.lookup
    })
    await settle()
    assert.equal(await p.locator('.modal').count(), 1)
    assert.match(await p.locator('.modal-title').innerText(), /软件详情/)
    await p.keyboard.press('Escape')
    await settle()
    await p.keyboard.press('Control+l')
    const message = p.locator('.toast.error-toast .notice-content span')
    await message.waitFor()
    await message.hover()
    await p.mouse.wheel(0, 220)
    await p.waitForFunction(() => document.querySelector('.toast span')?.scrollTop > 0)
    await click('关闭通知')
    await message.waitFor({ state: 'detached' })
  },
  { redactPaths: true },
)
