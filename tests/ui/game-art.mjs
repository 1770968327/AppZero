// Exercise the native artwork resolver without starting games or connecting to providers.
import assert from 'node:assert/strict'
import { mkdir, writeFile, copyFile } from 'node:fs/promises'
import { join } from 'node:path'
import { Resvg } from '@resvg/resvg-js'
import { scenario } from '../support/browser.mjs'

const square = (size) =>
  new Resvg(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="14" fill="#272457"/><path d="M15 44L30 12l7 13 6-4 9 23-20 9Z" fill="#61dcaf"/><path d="M30 12l6 29-21 3Z" fill="#fbdf72"/></svg>`,
  )
    .render()
    .asPng()
const icon = process.env.APPZERO_TEST_GAME_ICON
const wide = process.env.APPZERO_TEST_GAME_HERO
const title = icon ? '洛克王国：世界' : '星光冒险'
const short = process.argv.includes('--small')
const prefix = short ? 'art-small-' : 'art-'
await scenario(
  prefix + 'native',
  async ({ p, info, call, click, btn, navigate, settle, shot, close, ops }) => {
    const names = [title, '远山之歌', '幻境之旅', '群星', '流光之城']
    const paths = []
    for (const name of names) {
      const dir = join(info.root, 'Demo', name)
      await mkdir(dir, { recursive: true })
      const exe = join(dir, 'game.exe')
      await writeFile(exe, 'MZ inert game')
      paths.push(exe)
    }
    const folder = (i) => join(paths[i], '..')
    const launcher = join(folder(0), 'WeGameLauncher', 'game')
    await mkdir(launcher, { recursive: true })
    await writeFile(join(launcher, 'game.png'), square(64))
    if (icon) await copyFile(icon, join(launcher, 'game.ico'))
    else await writeFile(join(launcher, 'icon.png'), square(256))
    await writeFile(join(folder(1), 'game.png'), square(32))
    if (wide) await copyFile(wide, join(folder(2), 'banner.jpg'))
    else
      await writeFile(
        join(folder(2), 'hero.png'),
        new Resvg(
          '<svg xmlns="http://www.w3.org/2000/svg" width="720" height="300"><rect width="720" height="300" fill="#134358"/><circle cx="130" cy="200" r="78" fill="#f9e8b3"/></svg>',
        )
          .render()
          .asPng(),
      )
    await writeFile(
      join(folder(4), 'cover.png'),
      new Resvg(
        '<svg xmlns="http://www.w3.org/2000/svg" width="600" height="900"><rect width="600" height="900" fill="#301568"/><circle cx="345" cy="300" r="200" fill="#fd9979"/><path d="M0 550L310 239L600 580V900H0Z" fill="#9a4b92"/><path d="M0 470L250 615L600 366V900H0Z" fill="#452880"/></svg>',
      )
        .render()
        .asPng(),
    )
    const rows = await call({ op: 'gameCandidates', paths })
    assert.equal(rows.games.length, 5)
    await call({ op: 'gameAdd', ids: rows.games.map((g) => g.id) })
    await navigate('游戏与 MOD')
    const tile = btn('查看游戏 ' + title)
    const main = tile.locator('.foil-icon')
    const small = btn('查看游戏 远山之歌').locator('.foil-icon')
    await main.waitFor()
    await small.waitFor()
    await p.waitForFunction(() =>
      Array.from(document.querySelectorAll('.game-tile img')).every((el) => el.complete && el.naturalWidth),
    )
    assert.equal(await main.evaluate((el) => el.naturalWidth), 256)
    assert(await small.evaluate((el) => el.getBoundingClientRect().width * devicePixelRatio <= 32.5))
    assert.equal(await p.locator('.game-wide').count(), 1)
    assert.equal(await p.locator('.game-tile .foil-letter').count(), 1)
    await shot(prefix + 'light')
    await click('切换深色')
    await shot(prefix + 'dark')
    const box = await tile.locator('xpath=../..').boundingBox()
    await p.screenshot({
      path: '.checks/screenshots/' + prefix + 'card.png',
      clip: { x: box.x - 6, y: box.y - 16, width: box.width + 12, height: box.height + 22 },
    })
    // Re-enter with one icon replaced outside the app. Old covers must be
    // revalidated without sending unchanged images over IPC again.
    const poster = btn('查看游戏 流光之城').locator('.game-picture')
    const original = await poster.getAttribute('src')
    const posterId = await poster.evaluate((el) => el.closest('.game-tile').dataset.gameId)
    await navigate('软件管理')
    await writeFile(join(folder(1), 'game.png'), square(96))
    await p.evaluate((id) => {
      const send = window.sendToLab
      window.sendToLab = async (request) => {
        const result = await send(request)
        if (request.op === 'gameArt' && request.id === id && request.mode === 'poster') {
          window.reusedPoster = result === 'unchanged'
          window.sendToLab = send
        }
        return result
      }
    }, posterId)
    await navigate('游戏与 MOD')
    assert.equal(await poster.getAttribute('src'), original)
    assert.equal(await p.evaluate(() => window.reusedPoster), true)
    assert.equal(
      await small.evaluate(async (image) => {
        await image.decode()
        return image.naturalWidth
      }),
      96,
    )
    await tile.click()
    await p.locator('.game-banner .foil-icon').waitFor()
    assert.equal(await p.locator('.game-banner .foil-icon').evaluate((el) => el.naturalWidth), 256)
    await shot(prefix + 'drawer')
    await click('在线选图')
    await btn('搜索封面').waitFor()
    assert.equal(ops.includes('gameArtSearch'), false)
    await click('搜索封面')
    await p.getByText(/隔离测试不连接在线图库/).waitFor()
    await click('关闭选图')
    await settle()
    await close()
    await click('封面设置')
    await shot(prefix + 'settings')
    await p.locator('.art-modes button').last().click()
    await click('重新读取本机图片')
    await p.getByText(/已检查 5 款游戏/).waitFor()
    assert.equal((await call({ op: 'gameList' })).artwork.mode, 'local')
    await tile.click()
    await btn('本地选项').waitFor()
    await close()
    await click('封面设置')
    await p.locator('.art-modes button').nth(1).click()
    await p.locator('.art-credentials summary').click()
    await p.getByLabel('SteamGridDB API 密钥').fill('dummy-key')
    await p.getByLabel('IGDB 客户端 ID').fill('dummy-id')
    await p.getByLabel('IGDB 访问令牌').fill('dummy-token')
    await click('保存设置')
    await settle()
    assert.deepEqual((await call({ op: 'gameList' })).artwork, { mode: 'auto', grid: true, igdb: true })
    await tile.click()
    await click('在线选图')
    await btn('SteamGridDB').click()
    await btn('IGDB').click()
    await shot(prefix + 'search')
    assert(!ops.includes('gameLaunch'))
  },
  {
    redactPaths: true,
    deviceScaleFactor: short ? 1.5 : 1,
    viewport: short ? { width: 924, height: 590 } : { width: 1192, height: 764 },
  },
)
