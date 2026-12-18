// Offline fixtures exercise both physical image paths and the same React preview as the shelf.
import assert from 'node:assert/strict'
import { mkdir, writeFile, copyFile, readdir } from 'node:fs/promises'
import { join } from 'node:path'
import { Resvg } from '@resvg/resvg-js'
import { scenario } from '../support/browser.mjs'

const poster = (fill, accent = fill, size = 360) =>
  new Resvg(
    `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="${size}"><rect width="240" height="${size}" fill="${fill}"/><circle cx="150" cy="135" r="82" fill="${accent}"/></svg>`,
  )
    .render()
    .asPng()
const small = process.argv.includes('--small')
const prefix = small ? 'frame-small-' : 'frame-'
const art = process.env.APPZERO_TEST_GAME_ART
const icon = process.env.APPZERO_TEST_GAME_ICON

await scenario(
  prefix + 'settings',
  async ({ p, info, call, requests, ops, click, btn, shot, settle, wait, close, navigate }) => {
    const paths = []
    for (const [i, title] of ['艾尔登法环', '空洞骑士', '洛克王国：世界', '银白'].entries()) {
      const dir = join(info.root, 'Local', title)
      await mkdir(dir, { recursive: true })
      const exe = join(dir, 'game.exe')
      await writeFile(exe, 'MZ inert sample')
      paths.push(exe)
      if (i < 2 && art) {
        const source = join(art, i ? '367520' : '1245620')
        const path = (await readdir(source, { recursive: true })).find((file) =>
          /(^|[\\/])library_(600x900|capsule)(_schinese)?\.jpg$/i.test(file),
        )
        assert(path)
        await copyFile(join(source, path), join(dir, 'cover.jpg'))
      } else if (i === 2 && icon) await copyFile(icon, join(dir, 'game.ico'))
      else
        await writeFile(
          join(dir, 'cover.png'),
          [
            poster('#df5133', '#efb246'),
            poster('#2349d2', '#42deef'),
            poster('#ffbc12', '#2e94fb', 240),
            poster('#252525', '#ededed'),
          ][i],
        )
    }
    const games = await call({ op: 'gameCandidates', paths })
    await call({ op: 'gameAdd', ids: games.games.map((g) => g.id) })
    await navigate('游戏与 MOD')
    const wall = p.locator('.game-grid .game-tile')
    const look = async (card) =>
      card.evaluate((el) => {
        const face = el.querySelector('.game-face')
        const gild = getComputedStyle(el.querySelector('.game-gild'))
        return {
          mode: el.dataset.frame,
          tone: el.style.getPropertyValue('--tone'),
          secondary: el.style.getPropertyValue('--tone2'),
          saturation: el.style.getPropertyValue('--frame-sat'),
          edge: getComputedStyle(el.querySelector('.game-rim')).backgroundImage,
          beam: getComputedStyle(el.querySelector('.game-gild rect')).stroke,
          glow: getComputedStyle(face, '::before').opacity,
          transform: getComputedStyle(face).transform,
          sweep: getComputedStyle(el.querySelector('.game-sweep')).animationName,
          trail: gild.animationName,
          shadow: gild.filter,
        }
      })
    const loaded = async () =>
      p.waitForFunction(
        () =>
          document.querySelectorAll('.game-grid .game-tile img').length === 4 &&
          Array.from(document.querySelectorAll('.game-grid img')).every((el) => el.naturalWidth > 0),
      )
    await loaded()
    await settle()
    const original = await look(wall.first())
    const other = await look(wall.nth(1))
    const avatar = await look(wall.nth(2))
    console.log(
      'Hues',
      original.tone,
      original.secondary,
      other.tone,
      other.secondary,
      avatar.tone,
      avatar.secondary,
    )
    assert.equal(original.mode, 'auto')
    assert.notEqual(original.edge, other.edge)
    assert.notEqual(original.beam, other.beam)
    assert.notEqual(original.shadow, 'none')
    assert.equal((await look(wall.last())).saturation, '10%')
    assert.notEqual(avatar.tone, avatar.secondary)
    const openPanel = async () => {
      await click('封面设置')
      await click('卡片边框')
      await p.locator('.frame-preview .game-tile img').waitFor()
      await settle()
    }
    await openPanel()
    const card = p.locator('.frame-preview .game-tile')
    const slider = p.getByRole('slider', { name: '边框发光强度' })
    const toggle = (name) => p.getByRole('switch', { name }).click()
    assert.equal((await look(card)).edge, original.edge)
    assert.equal(await slider.inputValue(), '60')
    await shot(prefix + 'light')
    const overflow = await p
      .locator('.art-settings .modal-body')
      .evaluate((el) => [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight])
    assert.deepEqual(overflow, [0, 0])
    await click('预览下一款')
    await wait(280)
    assert.equal((await look(card)).edge, other.edge)
    await click('预览下一款')
    await wait(360)
    assert.equal((await look(card)).edge, avatar.edge)
    if (icon) await shot(prefix + 'icon')
    await click('预览上一款')
    await wait(300)
    await click('经典幻彩')
    assert.equal((await look(card)).mode, 'classic')
    await click('统一鎏金')
    const gold = await look(card)
    await click('预览上一款')
    await wait(300)
    assert.equal((await look(card)).edge, gold.edge)
    await slider.press('End')
    assert.equal(await slider.inputValue(), '100')
    assert.notEqual((await look(card)).shadow, 'none')
    await toggle('主题色环境光')
    await toggle('悬浮流光')
    await card.hover({ position: { x: 30, y: 60 } })
    await wait(460)
    const tilted = await look(card)
    assert.equal(tilted.glow, '0')
    assert.equal(tilted.sweep, 'none')
    assert.equal(tilted.trail, 'none')
    assert(tilted.transform.startsWith('matrix3d'))
    await toggle('3D 卡片动效')
    await toggle('悬浮流光')
    await card.hover({ position: { x: 40, y: 60 } })
    await wait(420)
    const flat = await look(card)
    assert.equal(flat.transform, 'none')
    assert.equal(flat.sweep, 'game-sweep')
    assert.equal(flat.trail, 'game-gold')
    await click('取消')
    await settle()
    assert.equal((await look(wall.first())).mode, 'auto')
    await click('切换深色')
    await settle()
    assert.notEqual((await look(wall.first())).edge, original.edge)
    await openPanel()
    await card.hover({ position: { x: 45, y: 49 } })
    await wait(950)
    await shot(prefix + 'dark')
    await click('统一鎏金')
    await slider.press('Home')
    await click('保存设置')
    await settle()
    assert.equal((await look(wall.first())).mode, 'gold')
    assert.equal((await look(wall.first())).glow, '0')
    assert(!ops.includes('gameArtPolicy'))
    await navigate('偏好设置')
    await navigate('游戏与 MOD')
    await loaded()
    await openPanel()
    assert.equal(await slider.inputValue(), '0')
    assert.equal((await look(card)).mode, 'gold')
    await click('恢复默认')
    await click('保存设置')
    await settle()
    assert.equal((await look(wall.first())).mode, 'auto')
    const before = await look(wall.nth(1))
    const custom = join(info.root, 'user.png')
    await writeFile(custom, poster('#1ed631'))
    requests.push(custom)
    await click('查看游戏 空洞骑士')
    await click('更换封面')
    await btn('恢复默认封面').waitFor()
    await close()
    await settle()
    const after = await look(wall.nth(1))
    assert.notEqual(after.edge, before.edge)
    assert.equal(after.tone, '130')
    assert(!ops.includes('gameLaunch'))
  },
  { motion: false, redactPaths: true, viewport: small ? { width: 850, height: 480 } : undefined },
)
