import { chromium } from 'playwright-core'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { readFile, mkdir } from 'node:fs/promises'
import { resolve, extname, sep } from 'node:path'
import { existsSync, readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import assert from 'node:assert/strict'

export function startDriver() {
  const pointer = resolve('.checks/drivers/current.sha256')
  assert(process.env.APPZERO_LAB_HASH || existsSync(pointer), 'Run tools/test.ps1 to prepare a lab driver')
  const digest = process.env.APPZERO_LAB_HASH || readFileSync(pointer, 'utf8').trim()
  assert(/^[a-f0-9]{64}$/i.test(digest), 'Invalid lab driver digest')
  const bin = resolve('.checks/drivers', 'lab-' + digest + '.exe')
  assert(existsSync(bin), 'Lab driver missing. Run tools/test.ps1 to rebuild it')
  assert.equal(
    createHash('sha256').update(readFileSync(bin)).digest('hex'),
    digest.toLowerCase(),
    'Lab driver changed',
  )
  const proc = spawn(bin, ['--lab-transport'], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true })
  const lines = createInterface({ input: proc.stdout })
  const pending = new Map()
  let counter = 0
  lines.on('line', (line) => {
    const data = JSON.parse(line)
    const pair = pending.get(data.id)
    if (!pair) throw Error('Unknown result')
    pending.delete(data.id)
    if (data.error) pair.reject(Error(data.error))
    else pair.resolve(data.result)
  })
  proc.on('exit', (code) => {
    for (const { reject } of pending.values()) reject(Error('Lab process exited with code ' + code))
  })
  const call = (input) =>
    new Promise((resolve, reject) => {
      const id = ++counter
      pending.set(id, { resolve, reject })
      proc.stdin.write(JSON.stringify({ id, input }) + '\n')
    })
  async function close() {
    if (proc.exitCode !== null) return
    const wait = once(proc, 'exit')
    proc.stdin.end('exit\n')
    await wait
  }
  return { call, close }
}

export async function scenario(
  label,
  fn,
  {
    viewport = { width: 1192, height: 764 },
    motion = true,
    syntheticRows = 0,
    redactPaths = false,
    nativeScrollbars = false,
    deviceScaleFactor = 1,
  } = {},
) {
  await mkdir('.checks/screenshots', { recursive: true })
  const driver = startDriver()
  const errors = [],
    external = [],
    ops = []
  let browser, p
  const requests = []
  try {
    const info = await driver.call({ op: 'labInfo' })
    assert.match(info.root, /\\AppZeroLab-[a-f0-9]{32}$/)
    const exe = [
      process.env.BROWSER_PATH,
      'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
      'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    ].find((f) => f && existsSync(f))
    browser = await chromium.launch({
      executablePath: exe,
      headless: true,
      // Headless Chromium normally suppresses the very scrollbars the layout tests check.
      ignoreDefaultArgs: nativeScrollbars ? ['--hide-scrollbars'] : undefined,
      chromiumSandbox: true,
      args: ['--disable-background-networking'],
    })
    const ctx = await browser.newContext({
      viewport,
      deviceScaleFactor,
      locale: 'zh-CN',
      reducedMotion: motion ? 'no-preference' : 'reduce',
    })
    p = await ctx.newPage()
    p.setDefaultTimeout(6000)
    if (process.argv.includes('--focus')) {
      p.on('console', (m) => {
        if (m.type() === 'debug') console.log('debug', m.text())
      })
      await p.addInitScript(() => {
        const show = (e) =>
          [
            e?.tagName,
            e?.getAttribute?.('aria-label') ||
              e?.getAttribute?.('placeholder') ||
              e?.className?.toString?.().slice(0, 32),
            e?.innerText?.slice(0, 15).replaceAll('\n', ' '),
          ].join('_')
        for (const event of ['focusin', 'focusout', 'pointerdown', 'click', 'keydown'])
          document.addEventListener(
            event,
            (e) => console.debug(event, e.key || '', show(e.target), ' -> ', show(document.activeElement)),
            true,
          )
        new MutationObserver((ms) => {
          for (const m of ms)
            if (m.target.id === 'root' || m.target.classList.contains('modal-holder'))
              console.debug(
                'hidden',
                m.target.id || m.target.className,
                m.target.getAttribute('aria-hidden'),
                show(document.activeElement),
              )
        }).observe(document, { subtree: true, attributes: true, attributeFilter: ['aria-hidden'] })
      })
    }
    p.on('console', (m) => {
      if (m.type() === 'error' || m.type() === 'warning') {
        errors.push(m.text())
        console.log('console', m.text().slice(0, 240))
      }
    })
    p.on('pageerror', (e) => {
      errors.push(e.stack)
      console.log('pageerror', e.stack)
    })
    const root = resolve(process.env.APPZERO_TEST_DIST || 'dist')
    await p.route('**/*', async (route) => {
      const url = new URL(route.request().url())
      if (url.origin !== 'http://localhost:1421') {
        external.push(url.href)
        return route.abort()
      }
      const path = resolve(
        root,
        '.' + (url.pathname === '/' ? '/index.html' : decodeURIComponent(url.pathname)),
      )
      if (!path.startsWith(root + sep)) return route.abort()
      const type = {
        '.html': 'text/html',
        '.js': 'text/javascript',
        '.css': 'text/css',
        '.svg': 'image/svg+xml',
        '.woff2': 'font/woff2',
      }[extname(path)]
      return route.fulfill({ body: await readFile(path), contentType: type || 'application/octet-stream' })
    })
    await p.exposeFunction('sendToLab', async (input) => {
      ops.push(input.op)
      const encodePath = (s) => JSON.stringify(s).slice(1, -1)
      const translate = (v, from, to) =>
        redactPaths && v != null
          ? JSON.parse(JSON.stringify(v).replaceAll(encodePath(from), encodePath(to)))
          : v
      const alias = 'D:\\演示'
      const response = translate(await driver.call(translate(input, alias, info.root)), info.root, alias)
      if (syntheticRows > 0 && input.op === 'inventory' && input.mode === 'desktop') {
        const template = response.find((a) => a.name === 'Prism Studio')
        return [
          ...response,
          ...Array.from({ length: syntheticRows }, (_, i) => ({
            ...template,
            id: 'stress:' + i,
            name: 'Zeta Mock ' + String(i + 1).padStart(5, '0'),
            publisher: '测试工作室 ' + (i % 47),
            bytes: i * 8192,
            version: '1.' + (i % 300),
          })),
        ]
      }
      // Exercise review performance entirely in the renderer. The native
      // engine never issued these IDs, so they cannot authorize an action.
      if (syntheticRows > 0 && input.op === 'transferList') {
        const file = response.files.find((f) => f.kind === '应用配置')
        assert(file)
        response.files = Array.from({ length: syntheticRows }, (_, i) => ({
          ...file,
          id: 'stress-data-' + i,
          size: 4096,
          relative: '预设 ' + i + '.json',
          source: 'D:\\工作区\\Prism\\预设 ' + i + '.json',
        }))
      }
      if (syntheticRows > 0 && input.op === 'plan' && input.mode === 'force') {
        const template = response.items.find((i) => !i.registry && !i.blocked)
        assert(template)
        response.items = Array.from({ length: syntheticRows }, (_, i) => ({
          ...template,
          id: 'review:' + i,
          kind: 'cache',
          nested: false,
          browsable: false,
          path: 'D:\\模拟预演\\程序-' + i + '\\Cache',
          files: 1,
          bytes: 4096,
          accounted: 4096,
          logical: 4096,
        }))
      }
      return response
    })
    await p.exposeFunction('labDialog', () => requests.shift() || null)
    await p.addInitScript(() => {
      let callback = 0
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => ++callback,
        unregisterCallback() {},
        invoke: async (cmd, payload) => {
          if (cmd === 'request') return window.sendToLab(payload.input)
          if (cmd === 'plugin:dialog|open') return window.labDialog()
          throw Error('unexpected action ' + cmd)
        },
      }
    })
    if (process.argv.includes('--large'))
      await p.addInitScript(() => {
        if (!localStorage.getItem('appzero:preferences'))
          localStorage.setItem('appzero:preferences', JSON.stringify({ fontSize: 18 }))
      })
    await p.goto('http://localhost:1421')
    const btn = (name, region = p) => region.getByRole('button', { name, exact: true })
    const click = async (name, region = p) => btn(name, region).click()
    const text = (s, region = p) => region.getByText(s, { exact: true })
    const wait = async (ms = 330) => p.waitForTimeout(ms)
    const shot = async (name) => {
      await wait(530)
      await p.screenshot({ path: resolve('.checks/screenshots', name + '.png') })
    }
    const settle = async () => {
      await p.locator('.busy-scrim').waitFor({ state: 'hidden' })
      await wait(motion ? 285 : 80)
    }
    const navigate = async (title) => {
      const parent = { 安装跟踪: '软件管理', 恢复中心: '恢复与记录', 操作时间线: '恢复与记录' }[title]
      const heading = title === '游戏与 MOD' ? '本地游戏' : (parent ?? title)
      const current = p.locator('.page:not([inert])')
      const item = btn(parent ?? title, p.locator('.sidebar'))
      if (!parent || !(await item.getAttribute('aria-current'))) await item.click()
      await current.getByRole('heading', { name: heading, exact: true, level: 1 }).waitFor()
      if (parent) {
        const tab = btn(title, current.locator('.section-tabs'))
        await tab.click()
        await current.locator('.section-tabs [aria-pressed="true"]').filter({ hasText: title }).waitFor()
      }
      await settle()
    }
    const menu = async (label) => {
      await p.getByRole('menuitem', { name: label, exact: true }).click()
      await settle()
    }
    const dlg = p.locator('.modal').last()
    const confirm = async (label) => {
      await p.getByRole('alertdialog').getByRole('button', { name: label, exact: true }).click()
      await settle()
    }
    const close = async () => {
      await click('关闭', dlg)
      await p.locator('.modal').first().waitFor({ state: 'hidden' })
      await settle()
    }
    await btn('查看 Prism Studio').waitFor()
    await p.evaluate(() => document.fonts.ready)
    await fn({
      p,
      call: driver.call,
      wait,
      btn,
      click,
      text,
      shot,
      navigate,
      menu,
      dlg,
      confirm,
      close,
      settle,
      requests,
      info,
      ops,
    })
    assert.deepEqual(external, [])
    assert.deepEqual(errors, [])
    console.log('PASS', label, ops.length, 'requests,', new Set(ops).size, 'operations')
  } catch (e) {
    if (p && !p.isClosed()) {
      console.log(ops, requests)
      console.log(
        (
          await p
            .locator('body')
            .innerText({ timeout: 1200 })
            .catch(() => 'No body available')
        ).slice(-1100),
      )
      await p
        .screenshot({ path: resolve('.checks/screenshots', 'failure-' + label + '.png'), timeout: 2500 })
        .catch(() => {})
    }
    throw e
  } finally {
    if (browser) await browser.close()
    await driver.close()
  }
}
