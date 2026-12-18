// No games are required. The lab driver uses inert files and a private Windows profile.
import assert from 'node:assert/strict'
import { copyFile, mkdir, readdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { Resvg } from '@resvg/resvg-js'
import { scenario } from '../support/browser.mjs'

const short = process.argv.includes('--small')
const systemReduced = process.argv.includes('--reduce')
const motionOff = process.argv.includes('--motion-off')
const prefix = short ? 'games-small-' : 'games-'
const titles = [
  [2358720, '黑神话：悟空'],
  [1426210, '双人成行'],
  [1245620, '艾尔登法环'],
  [1091500, '赛博朋克 2077'],
  [553420, 'TUNIC'],
  [1551360, '极限竞速：地平线 5'],
  [367520, '空洞骑士'],
  [1145360, '哈迪斯'],
  [413150, '星露谷物语'],
  [2001120, '双影奇境'],
]
const art = process.env.APPZERO_TEST_GAME_ART
const fixture = new Resvg(
  '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="360"><rect width="240" height="360" fill="#13539a"/><circle cx="134" cy="176" r="80" fill="#ffe97f"/></svg>',
)
  .render()
  .asPng()

async function seed(root) {
  const client = join(root, 'Applications', 'Steam')
  const apps = join(client, 'steamapps')
  const user = join(root, 'User', 'Roaming', 'EldenRing', '76561198000000000')
  await mkdir(user, { recursive: true })
  await writeFile(join(user, 'ER0000.sl2'), 'sample-save')
  for (const [i, [id, name]] of titles.entries()) {
    const folder = id === 1245620 ? 'ELDEN RING' : name
    const dir = join(apps, 'common', folder)
    await mkdir(dir, { recursive: true })
    await writeFile(join(dir, 'game.exe'), 'MZ inert game placeholder')
    await writeFile(
      join(apps, `appmanifest_${id}.acf`),
      `"AppState" {
      "appid" "${id}" "StateFlags" "4" "name" "${name}" "installdir" "${folder}"
      "SizeOnDisk" "73443940761" "LastPlayed" "${100 - i}"
    }`,
    )
    const cache = join(client, 'appcache', 'librarycache', String(id))
    await mkdir(cache, { recursive: true })
    if (art) {
      // Optional local art for visual QA only. No originals are changed or shipped.
      const source = join(art, String(id))
      for (const file of await readdir(source, { recursive: true })) {
        if (!/(^|[\\/])library_(600x900|capsule|hero)(_schinese)?\.(jpg|png|webp)$/i.test(file)) continue
        await mkdir(join(cache, file, '..'), { recursive: true })
        await copyFile(join(source, file), join(cache, file))
      }
    } else if (i < 8) {
      await mkdir(join(cache, 'hash'), { recursive: true })
      await writeFile(join(cache, 'hash', 'library_capsule_schinese.png'), fixture)
    }
  }
}

await scenario(
  prefix + 'library',
  async ({ p, click, btn, menu, info, requests, shot, settle, close, wait, navigate, ops, call }) => {
    if (motionOff) {
      await navigate('偏好设置')
      await p.getByRole('switch', { name: '界面动效' }).click()
      await p.locator('html.motion-off').waitFor()
    }
    await navigate('游戏与 MOD')
    await btn('手动添加游戏').waitFor()
    await shot(prefix + 'empty')
    await seed(info.root)
    await click('扫描游戏')
    const game = btn('查看游戏 艾尔登法环')
    await game.waitFor()
    await p.waitForFunction(
      (n) => document.querySelectorAll('.game-picture').length >= n,
      short ? 4 : art ? 10 : 8,
    )
    const tiles = p.locator('.game-tile')
    assert.equal(await tiles.count(), 10)
    const geometry = async () =>
      p.evaluate(() => {
        const row = document.querySelector('.game-grid')
        const scroller = document.querySelector('.game-scroll')
        const items = Array.from(row.children)
        return {
          columns: items.filter((i) => i.offsetTop === items[0].offsetTop).length,
          overflow: scroller.scrollWidth - scroller.clientWidth,
          bottom: items.at(-1).getBoundingClientRect().bottom,
          rowGap: getComputedStyle(row).rowGap,
          columnGap: getComputedStyle(row).columnGap,
        }
      })
    const layout = await geometry()
    console.log('game grid', layout)
    assert.equal(layout.overflow, 0)
    if (!short) {
      assert.equal(layout.columns, 5)
      assert(layout.bottom <= 764)
      assert.equal(layout.columnGap, '13px')
      assert.equal(layout.rowGap, '22px')
    }
    await p.locator('.toast').waitFor({ state: 'hidden' })
    const sweep = game.locator('.game-sweep')
    const sweepName = () => sweep.evaluate((el) => getComputedStyle(el).animationName)
    const face = tiles.nth(2).locator('.game-face')
    const pose = () =>
      face.evaluate((el) => {
        const style = getComputedStyle(el)
        const m = new DOMMatrix(style.transform === 'none' ? undefined : style.transform)
        const glint = getComputedStyle(el.querySelector('.game-shimmer'), '::before')
        const gold = getComputedStyle(el.querySelector('.game-gild rect'))
        return {
          yaw: m.m13,
          pitch: m.m23,
          light: new DOMMatrix(glint.transform === 'none' ? undefined : glint.transform).m41,
          offset: parseFloat(gold.strokeDashoffset),
          rim: Number(getComputedStyle(el.querySelector('.game-rim')).opacity),
          radius: parseFloat(style.borderRadius) / el.offsetWidth,
        }
      })
    // A screenshot of the settled pose can't catch a jump on entry or exit.
    const trace = () =>
      face.evaluate((el) => {
        const samples = []
        window.gameMotion = samples
        function frame() {
          samples.push(Number(getComputedStyle(el).getPropertyValue('--lifted')))
          if (window.gameMotion === samples && samples.length < 200) requestAnimationFrame(frame)
        }
        frame()
      })
    const verifyTransition = async (entering) => {
      const frames = await p.evaluate(() => {
        const samples = window.gameMotion
        delete window.gameMotion
        return samples
      })
      const phase = frames.filter((v) => v > 0.05 && v < 0.95)
      const jump = Math.max(...frames.slice(1).map((v, i) => Math.abs(v - frames[i])))
      assert(phase.length >= 4 && jump < 0.26, 'unexpected lift steps ' + frames.join(', '))
      assert(entering ? phase[0] < phase.at(-1) : phase[0] > phase.at(-1))
      console.log(
        entering ? 'card entry' : 'card return',
        phase.length,
        'intermediate frames, max step',
        jump.toFixed(3),
      )
    }
    const idle = await pose()
    assert(Math.abs(idle.rim - 0.56) < 0.001)
    assert(Math.abs(idle.radius - 0.062) < 0.002)
    assert.equal(await sweepName(), 'none')
    if (!short) await shot(prefix + 'still')
    if (!motionOff) await trace()
    await game.hover({ position: { x: 27, y: 56 } })
    if (!motionOff) {
      await p.waitForFunction(() => window.gameMotion.at(-1) >= 0.99)
    }
    assert.equal(await sweepName(), motionOff ? 'none' : 'game-sweep')
    if (systemReduced) {
      assert(await p.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches))
      // Global reduction still applies to navigation and idle cards.
      for (const element of [p.locator('.nav-btn').first(), tiles.nth(0).locator('.game-face')])
        assert(await element.evaluate((el) => parseFloat(getComputedStyle(el).transitionDuration) < 0.001))
    }
    const left = await pose()
    if (!motionOff) {
      await verifyTransition(true)
      await wait(180)
    }
    const tilt = async () => game.evaluate((el) => getComputedStyle(el.parentElement).transform)
    const first = await tilt()
    await game.hover({ position: { x: 130, y: 190 } })
    await wait(330)
    const right = await pose()
    if (motionOff) {
      assert.equal(first, 'none')
      assert.equal(left.offset, right.offset)
      assert.equal(left.light, right.light)
    } else {
      assert(first.startsWith('matrix3d'))
      assert.notEqual(first, await tilt())
      assert(left.yaw * right.yaw < 0 && left.pitch * right.pitch < 0)
      assert(left.light < 0 && right.light > 0)
      assert.notEqual(left.offset, right.offset)
    }
    await shot(prefix + 'light')
    if (!motionOff) {
      await trace()
      await p.mouse.move(310, 80)
      await p.locator('.game-tile[data-tilting]').waitFor({ state: 'detached' })
      await verifyTransition(false)
      assert.equal(await tilt(), 'none')
      assert.equal(await sweepName(), 'none')
    }
    await click('切换深色')
    await wait(320)
    if (!short) await shot(prefix + 'dark-still')
    await game.hover({ position: { x: 109, y: 83 } })
    await wait(1000)
    if (!motionOff) {
      const effect = await sweep.evaluate((el) => el.getAnimations()[0]?.effect?.getComputedTiming())
      assert.equal(effect?.progress, 1)
      assert.equal(effect?.iterations, 1)
    }
    await shot(prefix + 'dark')
    await game.click()
    await p.locator('.save-place').filter({ hasText: 'EldenRing' }).waitFor()
    await p.getByText('2 份 ME3 配置').waitFor()
    assert.equal(ops.includes('gameLaunch'), false)
    await shot(prefix + 'details')
    const coverInset = await p.locator('.game-drawer').evaluate((drawer) => {
      const cover = drawer.querySelector('.game-banner')
      return cover.getBoundingClientRect().left - drawer.getBoundingClientRect().left
    })
    assert.equal(coverInset, 0, 'Game banner should reach the left edge of the drawer')
    await click('管理存档位置')
    await p.getByText('ME3 存档', { exact: true }).waitFor()
    await p.getByText('本机账号', { exact: true }).waitFor()
    const folder = join(info.root, 'User', 'My Saves')
    await mkdir(folder)
    await writeFile(join(folder, 'sample.sav'), 'custom sample')
    requests.push(folder)
    await click('指定存档目录')
    await p.getByText('手动指定', { exact: true }).waitFor()
    await shot(prefix + 'locations')
    await click('完成')
    await settle()
    assert((await p.locator('.save-place').innerText()).includes('My Saves'))
    await click('编辑名称')
    await p.getByLabel('游戏显示名').fill('黄金树')
    await click('保存名称')
    await p.locator('.game-title').filter({ hasText: '黄金树' }).waitFor()
    await click('收藏游戏')
    const custom = join(info.root, 'custom.png')
    await writeFile(custom, fixture)
    requests.push(custom)
    await click('更换封面')
    await btn('恢复默认封面').waitFor()
    await close()
    await click('扫描游戏')
    await btn('扫描游戏').waitFor()
    await click('收藏')
    assert.equal(await tiles.count(), 1)
    await click('查看游戏 黄金树')
    await p.locator('.save-place').filter({ hasText: 'My Saves' }).waitFor()
    await click('恢复默认封面')
    await click('管理存档位置')
    await p
      .locator('.modal')
      .last()
      .getByRole('button', { name: /移除位置记录/ })
      .click()
    await p.getByText('手动指定', { exact: true }).waitFor({ state: 'hidden' })
    await click('完成')
    await settle()
    assert((await p.locator('.save-place').innerText()).includes('EldenRing'))
    await click('MOD 管理', p.locator('.game-drawer'))
    await p.locator('.mod-workbench').waitFor()
    await p.locator('.page-heading').getByText('黄金树', { exact: true }).waitFor()
    await click('全部配置')
    await click('返回游戏库')
    await btn('查看游戏 黄金树').waitFor()
    await click('有 MOD')
    assert.equal(await tiles.count(), 1)
    await click('全部')
    await p.getByPlaceholder('搜索游戏').fill('黄金树')
    assert.equal(await tiles.count(), 1)
    await click('清空搜索')
    await click('卡片大小')
    await menu('紧凑卡片')
    if (!short) assert.equal((await geometry()).columns, 6)
    await click('查看游戏 黄金树')
    await click('从游戏库隐藏')
    await settle()
    assert.equal(await tiles.count(), 9)
    await click('更多游戏操作')
    await menu('已隐藏的游戏')
    await click('恢复显示 黄金树')
    await close()
    assert.equal(await tiles.count(), 10)
    const local = join(info.root, 'Games', 'Sunset')
    await mkdir(local, { recursive: true })
    const program = join(local, 'Sunset.exe')
    await writeFile(program, 'MZ inert title')
    await writeFile(join(local, 'setup.exe'), 'MZ ignored')
    requests.push(join(info.root, 'Games'))
    await click('更多游戏操作')
    await menu('选择游戏目录')
    await click('添加所选 · 1')
    await btn('查看游戏 Sunset').waitFor()
    assert.equal(await tiles.count(), 11)
    const loaded = await call({ op: 'gameList' })
    assert.equal(loaded.games.length, 11)
    assert.deepEqual(loaded.games.find((g) => g.id === 'steam-1245620').prefs.folders, [])
    await click('查看游戏 黄金树')
    await click('存档备份')
    await p
      .locator('.modal')
      .last()
      .getByRole('checkbox', { name: /EldenRing/ })
      .click()
    await click('到备份页')
    await p.getByRole('heading', { name: '搬家与备份', level: 1 }).waitFor()
    await p.locator('.azt-hero').filter({ hasText: '开始备份 · 已选 1' }).click()
    await click('额外资料 · 1')
    await p.locator('.azt-path').filter({ hasText: '76561198000000000' }).waitFor()
    await click('加入检查')
    await click('检查资料')
    await p.getByText('ER0000.sl2', { exact: false }).first().waitFor()
    assert(!ops.some((op) => ['uninstall', 'gameLaunch', 'modBackup', 'transferWrite'].includes(op)))
  },
  { motion: !systemReduced, redactPaths: true, viewport: short ? { width: 850, height: 480 } : undefined },
)
