// Offline component test. Only the test process supplies a simulated Tauri bridge.
import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import { chromium } from 'playwright-core'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import pkg from '../../package.json' with { type: 'json' }
const executablePath = [
  process.env.BROWSER_PATH,
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
].find((p) => p && existsSync(p))
const output = resolve('.checks/screenshots/setup')
await mkdir(output, { recursive: true })
const browser = await chromium.launch({
  executablePath,
  headless: true,
  args: ['--no-first-run', '--disable-background-networking'],
})
const errors = []
const initial = {
  folder: 'C:\\Users\\Lin\\AppData\\Local\\Programs\\AppZero',
  version: pkg.version,
  previous: null,
  operation: 'install',
  bytes: 12837718,
  free: 112381103241,
  menu: true,
  desktop: true,
  menuBlocked: false,
  desktopBlocked: false,
  issue: null,
  lab: false,
}
async function create(settings = {}, width = 820, height = 514, reduce = false, scale = 1) {
  const p = await browser.newPage({
    deviceScaleFactor: scale,
    viewport: { width, height },
    reducedMotion: reduce ? 'reduce' : 'no-preference',
    colorScheme: 'light',
  })
  p.setDefaultTimeout(4500)
  p.on('pageerror', (e) => errors.push(e.message))
  p.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text())
  })
  await p.route('**/*', (route) => {
    const url = new URL(route.request().url())
    if (url.hostname !== 'installer.test' || url.pathname.includes('..')) return route.abort()
    return route.fulfill({
      path: resolve('out/staging/installer-ui', url.pathname === '/' ? 'index.html' : url.pathname.slice(1)),
    })
  })
  await p.addInitScript(
    (info) => {
      let onEvent
      window.installerTest = { closed: false, launched: false, ops: [], picker: null }
      window.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: 'main' },
          currentWebview: { windowLabel: 'main', label: 'main' },
        },
        transformCallback(fn) {
          onEvent = fn
          return 1
        },
        async invoke(cmd, params) {
          const t = window.installerTest
          switch (cmd) {
            case 'plugin:event|listen':
              return 1
            case 'read_setup':
            case 'inspect_folder':
              return info
            case 'choose_folder':
              return t.picker
            case 'plugin:window|close':
              t.closed = true
              return
            case 'start_installed':
              t.launched = true
              return
            case 'apply_setup':
              t.ops.push(params.plan)
              return new Promise((accept, reject) => {
                t.accept = accept
                t.reject = reject
                t.stage = (payload) => onEvent({ payload })
              })
            default:
              throw Error('Unexpected native call ' + cmd)
          }
        },
      }
    },
    { ...initial, ...settings },
  )
  await p.goto('https://installer.test/')
  await p.locator('h1').waitFor()
  await p.evaluate(async () => {
    await document.fonts.ready
  })
  return p
}
const click = (p, name) => p.getByRole('button', { name, exact: true }).click()
async function shot(p, name) {
  await p.waitForTimeout(410)
  const { w, h, x, fonts } = await p.evaluate(() => {
    const el = document.querySelector('main')
    return {
      w: el.scrollWidth - el.clientWidth,
      h: el.scrollHeight - el.clientHeight,
      x: document.body.scrollWidth - innerWidth,
      fonts: document.fonts.check('16px AZRound'),
    }
  })
  assert.equal(w, 0, name + ' containment')
  assert.equal(x, 0, name + ' outer viewport')
  assert(fonts)
  if (name !== 'narrow') assert(h < 2, name + ' scrolls by ' + h)
  await p.screenshot({ path: resolve(output, name + '.png') })
}
async function recordPreview() {
  const p = await create({}, 820, 514, false, 2)
  await mkdir('out/previews', { recursive: true })
  await p.waitForTimeout(700)
  await p.screenshot({ path: 'out/previews/AppZero-Setup.png' })
  await click(p, '切换深色')
  await p.mouse.move(4, 460)
  await p.waitForTimeout(500)
  await p.screenshot({ path: 'out/previews/AppZero-Setup-Dark.png' })
  await click(p, '切换浅色')
  await p.mouse.move(200, 405)
  await p.evaluate(() => {
    const cursor = document.createElement('div')
    cursor.id = 'demo-pointer'
    cursor.style.cssText =
      'position:fixed;z-index:50;left:0;top:0;pointer-events:none;transform:translate(200px,405px);filter:drop-shadow(0 1px 1px #24264a55)'
    cursor.innerHTML =
      '<svg width="19" height="23" viewBox="0 0 19 23"><path d="M1 1L17 14L10.5 14.3L6.5 21Z" stroke-linejoin="round" stroke="white" stroke-width="1.6" fill="#162039"/></svg>'
    document.body.appendChild(cursor)
  })
  const cdp = await p.context().newCDPSession(p)
  const frames = []
  cdp.on('Page.screencastFrame', ({ data, sessionId, metadata }) => {
    frames.push([metadata.timestamp, Buffer.from(data, 'base64')])
    cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {})
  })
  await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 95, everyNthFrame: 1 })
  async function act(label) {
    const btn = p.getByRole('button', { name: label, exact: true })
    const box = await btn.boundingBox()
    const x = box.x + box.width * 0.6,
      y = box.y + box.height * 0.54
    await p.evaluate(
      ({ x, y }) => {
        const point = document.getElementById('demo-pointer')
        point.style.transition = 'transform 490ms cubic-bezier(.3,0,.18,1)'
        point.style.transform = 'translate(' + x + 'px,' + y + 'px)'
      },
      { x, y },
    )
    await p.waitForTimeout(510)
    await p.mouse.move(x, y)
    await p.mouse.down()
    await p.waitForTimeout(130)
    await p.mouse.up()
    await p.waitForTimeout(400)
  }
  await p.waitForTimeout(1250)
  await act('切换深色')
  await p.waitForTimeout(1250)
  await act('切换浅色')
  await p.waitForTimeout(600)
  await act('立即安装')
  await p.getByRole('progressbar').waitFor()
  for (const step of ['prepare', 'files', 'shortcuts', 'commit', 'verify']) {
    await p.evaluate((v) => window.installerTest.stage(v), step)
    await p.waitForTimeout(570)
  }
  await p.evaluate(() => window.installerTest.accept(false))
  await p.waitForTimeout(2000)
  await cdp.send('Page.stopScreencast')
  await p.close()
  assert(frames.length > 45)
  const movie = spawn(
    process.env.FFMPEG || 'ffmpeg',
    [
      '-v',
      'error',
      '-y',
      '-f',
      'image2pipe',
      '-framerate',
      '30',
      '-vcodec',
      'mjpeg',
      '-i',
      'pipe:0',
      '-c:v',
      'libx264',
      '-preset',
      'fast',
      '-crf',
      '17',
      '-pix_fmt',
      'yuv420p',
      '-movflags',
      '+faststart',
      'out/previews/AppZero-Setup.mp4',
    ],
    { stdio: ['pipe', 'ignore', 'inherit'], windowsHide: true },
  )
  const done = once(movie, 'close')
  let idx = 0
  for (let t = frames[0][0]; t <= frames.at(-1)[0] + 0.6; t += 1 / 30) {
    while (idx + 1 < frames.length && frames[idx + 1][0] <= t) idx++
    if (!movie.stdin.write(frames[idx][1])) await once(movie.stdin, 'drain')
  }
  movie.stdin.end()
  const [status] = await done
  assert.equal(status, 0)
}
try {
  if (process.argv.includes('--preview')) await recordPreview()
  const p = await create()
  await shot(p, 'install')
  await click(p, '切换深色')
  await shot(p, 'dark')
  await click(p, '切换浅色')
  await p.getByRole('button', { name: /安装说明/ }).click()
  await p.getByRole('dialog').waitFor()
  await shot(p, 'details')
  await p.keyboard.press('Escape')
  assert.equal(await p.evaluate(() => window.installerTest.closed), false)
  await p.evaluate(() => {
    window.installerTest.picker = null
  })
  await click(p, '更改')
  assert.equal(await p.locator('input[readonly]').inputValue(), initial.folder)
  await p.evaluate((data) => {
    window.installerTest.picker = { ...data, folder: 'F:\\临时 文件\\AppZero', free: 1 }
  }, initial)
  await click(p, '更改')
  assert(await p.getByRole('button', { name: '立即安装' }).isDisabled())
  await click(p, '恢复默认')
  await p.getByText('创建桌面快捷方式', { exact: true }).click()
  await click(p, '立即安装')
  await p.getByRole('progressbar').waitFor()
  await p.evaluate(() => window.installerTest.stage('files'))
  await shot(p, 'progress')
  await click(p, '关闭')
  assert.equal(await p.evaluate(() => window.installerTest.closed), false)
  await p.evaluate(() => window.installerTest.reject('正在使用净空，请退出后重试。'))
  await p.getByRole('alert').waitFor()
  await shot(p, 'error')
  await click(p, '立即安装')
  await p.getByRole('progressbar').waitFor()
  await p.evaluate(() => window.installerTest.accept(false))
  await p.getByText('安装完成', { exact: true }).waitFor()
  await shot(p, 'done')
  await click(p, '启动净空')
  const result = await p.evaluate(() => window.installerTest)
  assert(result.closed && result.launched)
  assert.equal(result.ops.length, 2)
  assert(!result.ops[1].desktop && result.ops[1].menu)
  await p.close()
  for (const [op, prev] of [
    ['repair', pkg.version],
    ['update', '0.10.0'],
    ['newer', '99.0.0'],
  ]) {
    const view = await create({ operation: op, previous: prev })
    await shot(view, op)
    if (op === 'repair') {
      await click(view, '卸载')
      await view.getByText('卸载净空', { exact: true }).waitFor()
      await shot(view, 'remove')
      await view.keyboard.press('Escape')
      await view.getByText('管理净空', { exact: true }).waitFor()
      await click(view, '卸载')
      await click(view, '确认卸载')
      await view.getByRole('progressbar').waitFor()
      assert.equal(await view.evaluate(() => window.installerTest.ops[0].operation), 'remove')
      await view.evaluate(() => window.installerTest.accept(false))
      await view.getByText('卸载完成', { exact: true }).waitFor()
      assert.equal(await view.getByText('启动净空').count(), 0)
    }
    await view.close()
  }
  const long = await create(
    { folder: 'D:\\' + '很长的中文文件夹\\'.repeat(12) + 'AppZero', desktopBlocked: true, desktop: false },
    745,
    455,
    true,
  )
  await shot(long, 'compact')
  assert(await long.locator('input[type=checkbox]').first().isDisabled())
  await long.close()
  const small = await create({}, 560, 400, true)
  await shot(small, 'narrow')
  await small.close()
  assert.deepEqual(errors, [])
  console.log(
    'PASS setup light, dark, keyboard, path, conflict, space, retry, busy/exit, launch, repair, update, newer, uninstall, compact and reduced motion',
  )
} finally {
  await browser.close()
}
