// Native fixture + real renderer. Deliberately no game launches or shell actions.
import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { Resvg } from '@resvg/resvg-js'
import { scenario } from '../support/browser.mjs'

const small = process.argv.includes('--small')
const off = process.argv.includes('--motion-off')
const reduced = process.argv.includes('--reduce')
const prefix = small ? 'motion-small' : 'motion'

await scenario(
  prefix,
  async ({ p, info, call, btn, click, navigate, wait, ops }) => {
    const paths = []
    const poster = new Resvg(
      '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="600"><rect width="400" height="600" fill="#383273"/><circle cx="200" cy="200" r="136" fill="#81cdff"/></svg>',
    )
      .render()
      .asPng()
    for (let i = 1; i <= 20; i++) {
      const dir = join(info.root, 'Local', 'Game ' + i)
      await mkdir(dir, { recursive: true })
      const exe = join(dir, 'game.exe')
      await writeFile(exe, 'MZ inert file')
      await writeFile(join(dir, 'cover.png'), poster)
      paths.push(exe)
    }
    const found = await call({ op: 'gameCandidates', paths })
    assert.equal(found.games.length, 20)
    await call({ op: 'gameAdd', ids: found.games.map((g) => g.id) })
    if (off) {
      await navigate('偏好设置')
      await p.getByRole('switch', { name: '界面动效' }).click()
      await p.locator('html.motion-off').waitFor()
    }
    await navigate('游戏与 MOD')
    await btn('查看游戏 Game 3').waitFor()
    const grid = p.locator('.game-scroll')
    const drawer = p.locator('.game-drawer')
    const settled = async () =>
      p.waitForFunction(() => {
        const el = document.querySelector('.game-drawer')
        return el && getComputedStyle(el).transform === 'none' && getComputedStyle(el).opacity === '1'
      })
    const pressure = (el) =>
      el.evaluate((node) => {
        const face = node.closest('.game-face')
        if (face) return parseFloat(getComputedStyle(face).scale) || 1
        const t = getComputedStyle(node).transform
        return t === 'none' ? 1 : new DOMMatrix(t).m11
      })
    // Use stable game identities, including when Radix makes the grid inert.
    const trace = () =>
      p.evaluate(() => {
        const card = (i) =>
          document.querySelector(`.game-open[aria-label="查看游戏 Game ${i}"]`).closest('.game-tile')
        const target = card(3),
          neighbor = card(1)
        const image = neighbor.querySelector('.game-picture')
        const frames = (window.gameReorder = [])
        const sample = () => {
          const side = document.querySelector('.game-drawer')
          const r = side?.getBoundingClientRect()
          frames.push({
            x: target.getBoundingClientRect().left,
            n: neighbor.getBoundingClientRect().left,
            top: target.dataset.reordering === 'favorite',
            opacity: image && getComputedStyle(image).opacity,
            side: r && [r.width, r.height, side.offsetWidth, innerHeight, r.top],
          })
          if (window.gameReorder === frames && frames.length < 200) requestAnimationFrame(sample)
        }
        sample()
      })
    const samples = async () =>
      p.evaluate(() => {
        const a = window.gameReorder
        delete window.gameReorder
        return a
      })
    const checkShift = async (pin) => {
      await p.waitForFunction(() => !document.querySelector('.game-tile[data-reordering]'))
      await wait(55)
      const frames = await samples()
      const a = frames[0],
        b = frames.at(-1)
      assert.equal(a.x > b.x, pin)
      assert.equal(a.n < b.n, pin)
      assert(
        frames.every((frame) => frame.opacity === '1'),
        'An existing cover replayed its fade during reorder',
      )
      for (const key of ['x', 'n']) {
        const inBetween = frames.filter((f) => Math.abs(a[key] - f[key]) > 1 && Math.abs(b[key] - f[key]) > 1)
        if (off) assert.equal(inBetween.length, 0)
        else {
          console.log(pin ? 'pin' : 'unpin', key, inBetween.length, 'intermediate frames')
          assert(inBetween.length >= 4)
          if (key === 'x') assert(inBetween.some((f) => f.top))
        }
      }
    }
    const press = async (el) => {
      await el.hover()
      await wait(260)
      await p.mouse.down()
      await wait(125)
      if (off) assert.equal(await pressure(el), 1)
      else {
        await p.waitForFunction(() =>
          Array.from(document.querySelectorAll('.game-face,.detail-star')).some((el) => {
            const s = getComputedStyle(el)
            return (
              parseFloat(s.scale) < 0.989 ||
              (el.matches('.detail-star') && s.transform !== 'none' && new DOMMatrix(s.transform).m11 < 0.989)
            )
          }),
        )
        assert((await pressure(el)) < 0.989)
      }
    }
    const one = btn('查看游戏 Game 3')
    await p.waitForFunction(() => {
      const cover = document.querySelector('.game-tile .game-picture[data-loaded]')
      return cover && getComputedStyle(cover).opacity === '1'
    })
    await one.hover()
    await wait(380)
    await trace()
    await click('收藏 Game 3')
    await btn('取消收藏 Game 3').waitFor()
    await checkShift(true)
    await press(one)
    await trace()
    await p.mouse.up()
    await settled()
    await wait(55)
    const side = (await samples()).map((f) => f.side).filter(Boolean)
    assert(
      side.length &&
        side.every(([w, h, target, win, top]) => Math.abs(w - target) < 1 && h === win && top === 0),
    )
    assert.equal(await drawer.evaluate((el) => el.getBoundingClientRect().right), p.viewportSize().width)
    const favorite = btn('取消收藏', drawer)
    await press(favorite)
    await trace()
    await p.mouse.up()
    await btn('收藏游戏', drawer).waitFor()
    await checkShift(false)
    await p.keyboard.press('Escape')
    await drawer.waitFor({ state: 'detached' })
    await p.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === '查看游戏 Game 3')
    await p.keyboard.press('Enter')
    await drawer.waitFor()
    await p.keyboard.press('Escape')
    await drawer.waitFor({ state: 'detached' })
    assert.equal(await p.locator('.game-tile[data-reordering],.scrim').count(), 0)
    await click('切换深色')
    await grid.evaluate((el) => el.scrollTo(0, el.scrollHeight))
    await wait(430)
    const scrolled = await grid.evaluate((el) => el.scrollTop)
    assert(scrolled > 0)
    const last = btn('查看游戏 Game 20')
    await last.click()
    await settled()
    await click('编辑名称', drawer)
    await p.getByLabel('游戏显示名').fill('cancelled')
    await p.keyboard.press('Escape')
    await btn('编辑名称', drawer).waitFor()
    assert.equal(await drawer.count(), 1)
    await click('存档备份', drawer)
    await p.locator('.modal').nth(1).waitFor()
    await p.keyboard.press('Escape')
    await p.locator('.modal').nth(1).waitFor({ state: 'detached' })
    assert.equal(await drawer.count(), 1)
    await p.locator('.scrim').click({ position: { x: 100, y: 100 } })
    await drawer.waitFor({ state: 'detached' })
    assert.equal(await grid.evaluate((el) => el.scrollTop), scrolled)
    await last.click()
    await settled()
    await click('关闭', drawer)
    await drawer.waitFor({ state: 'detached' })
    assert(!ops.some((op) => ['gameLaunch', 'reveal', 'transferWrite'].includes(op)))
  },
  { motion: !reduced, redactPaths: true, viewport: small ? { width: 850, height: 480 } : undefined },
)
