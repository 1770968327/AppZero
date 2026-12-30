// A settled screenshot misses the one-pixel scrollbar caused by a moving highlight.
import assert from 'node:assert/strict'
import pkg from '../../package.json' with { type: 'json' }
import { scenario } from '../support/browser.mjs'

const small = process.argv.includes('--small')
const viewport = small ? { width: 850, height: 480 } : { width: 1192, height: 764 }
const motion = !process.argv.includes('--reduce')
const label = 'highlights-' + viewport.width + (motion ? '' : '-reduced')

function watchFrames() {
  const nav = document.querySelector('.sidebar nav')
  const size = () => [nav.clientWidth, nav.clientHeight, nav.scrollHeight].join('/')
  const baseline = size()
  const results = (window.highlightReport = { frames: 0, baseline, errors: {} })
  function record(element, issue, magnitude) {
    const page = document.querySelector('.page:not([inert])')?.dataset.page
    const key = [page, element.className || element.tagName, issue].join(' ')
    results.errors[key] = Math.max(results.errors[key] || 0, magnitude)
  }
  function sample() {
    results.frames++
    if (baseline !== size()) record(nav, 'changed dimensions ' + size(), 1)
    if (nav.scrollHeight > nav.clientHeight) record(nav, 'height', nav.scrollHeight - nav.clientHeight)
    if (nav.scrollLeft) record(nav, 'scrolled sideways', nav.scrollLeft)
    for (const el of document.querySelectorAll('nav, .tabs, div, section, ul')) {
      if (!el.clientWidth) continue
      const extra = el.scrollWidth - el.clientWidth
      if (
        extra > 0 &&
        (el === nav ||
          el.matches('.tabs, .section-tabs') ||
          /auto|scroll/.test(getComputedStyle(el).overflowX))
      ) {
        // Trial filters can be scrolled only as far as the actual row of buttons.
        if (el.matches('.trial-tabs .tabs')) {
          const beyondButtons = el.scrollWidth - el.querySelector('.tab-list').offsetWidth
          if (beyondButtons > 0) record(el, 'extra filter width', beyondButtons)
        } else if (!el.matches('.disk-strip, .azt-bulk')) record(el, 'width', extra)
      }
      if (el.matches('.tabs, .section-tabs') && el.scrollHeight > el.clientHeight)
        record(el, 'height', el.scrollHeight - el.clientHeight)
    }
    requestAnimationFrame(sample)
  }
  sample()
}

await scenario(
  label,
  async ({ p, click, wait, settle, dlg, close, menu, call }) => {
    await settle()
    await p.evaluate(watchFrames)
    const sidebar = p.locator('.sidebar')
    const version = sidebar.locator('.side-base .version')
    assert.equal(await version.innerText(), 'v' + pkg.version)
    assert(await version.isVisible())
    const brand = sidebar.locator('.logo-brand[data-tauri-drag-region]')
    assert.equal(await brand.textContent(), 'AppZero')
    const draggable = await brand.evaluate((el) => {
      const icon = el.querySelector('img')
      const { x, y, width, height } = icon.getBoundingClientRect()
      return icon.naturalWidth > 0 && document.elementFromPoint(x + width / 2, y + height / 2) === el
    })
    assert(draggable, 'The logo must leave the window drag region accessible')
    assert.deepEqual(await sidebar.locator('nav .nav-btn').allTextContents(), [
      '软件管理',
      '残留扫描',
      '游戏与 MOD',
      '视频管理',
      '空间分析',
      '启动与后台',
      '恢复与记录',
      '搬家与备份',
    ])
    // An outgoing page can remain mounted while it folds away.
    const current = p.locator('.page:not([inert])')
    const nav = async (name) => {
      const item = sidebar.getByRole('button', { name, exact: true })
      await item.hover()
      await item.click({ delay: 90 })
      const heading = name === '游戏与 MOD' ? '本地游戏' : name
      await p.locator('.page:not([inert]) h1').filter({ hasText: heading }).waitFor()
      await settle()
      assert.equal(await item.getAttribute('aria-current'), 'page')
    }
    let switches = 0
    const tabs = async (region) => {
      const buttons = region.locator('.tabs button')
      await buttons.first().waitFor()
      const count = await buttons.count()
      assert(count > 1)
      for (const i of [count - 1, 0, ...Array.from({ length: count - 1 }, (_, i) => i + 1), 0]) {
        await buttons.nth(i).click()
        await wait(65)
        assert.equal(await buttons.nth(i).getAttribute('aria-pressed'), 'true')
        switches++
      }
      await settle()
    }

    await nav('启动与后台')
    // Select the subpage while the parent is still rotating. The indicator
    // can otherwise pick up a 1px vertical offset from the 3D projection.
    await sidebar.getByRole('button', { name: '软件管理' }).click()
    await current
      .locator('.section-tabs button')
      .last()
      .evaluate(async (button) => {
        for (let i = 0; i < 3; i++) await new Promise(requestAnimationFrame)
        button.click()
      })
    await current.locator('.section-tabs [aria-pressed="true"]').filter({ hasText: '安装跟踪' }).waitFor()
    await settle()
    await nav('软件管理')
    await nav('恢复与记录')
    await sidebar.getByRole('button', { name: '启动与后台' }).hover()
    await wait(190)
    await p.screenshot({ path: '.checks/screenshots/' + label + '.png' })
    await nav('启动与后台')
    await tabs(current)
    await click('添加启动项')
    await settle()
    await tabs(dlg)
    await close()
    await nav('恢复与记录')
    for (const name of ['恢复中心', '操作时间线']) {
      await click(name, current.locator('.section-tabs'))
      await settle()
      assert.equal(await sidebar.locator('[aria-current="page"]').innerText(), '恢复与记录')
      assert.equal(await current.locator('.section-tabs [aria-pressed="true"]').innerText(), name)
      await tabs(current)
    }
    await nav('搬家与备份')
    await tabs(current)
    await nav('偏好设置')
    await click('深色')
    await click('系统字体')
    await click('轻卸圆')
    await nav('软件管理')
    await tabs(current)
    await click('查看 Prism Studio')
    await click('预演与占用')
    await settle()
    await tabs(dlg)
    await close()
    await click('查看 Orbit Notes')
    await click('软件关联图谱')
    await settle()
    await tabs(dlg)
    await click('关闭', dlg)
    await settle()
    await close()
    await click('筛选软件')
    await menu('按厂商分组')
    await dlg.getByText('Orbit Works', { exact: true }).first().click()
    await settle()
    await tabs(dlg)
    await close()
    await nav('残留扫描')
    await click('跨盘深度扫描')
    await click('快速扫描')
    await tabs(current.locator('.tool-tabs'))
    await nav('游戏与 MOD')
    await tabs(current)
    await nav('空间分析')
    await nav('软件管理')
    await click('安装跟踪', current.locator('.section-tabs'))
    await settle()
    if (small) {
      await click('开始试用')
      await dlg.getByPlaceholder('例如 Tiny Planet').fill('Tiny Planet')
      await click('手动开始', dlg)
    } else await click('手动跟踪')
    await settle()
    await current.locator('.section-tabs .live-dot').waitFor()
    await click('软件列表', current.locator('.section-tabs'))
    await settle()
    assert.equal(await sidebar.locator('.nav-btn .live-dot').count(), 1)
    await click('正在跟踪', p.locator('.titlebar'))
    await current.locator('.section-tabs [aria-pressed="true"]').filter({ hasText: '安装跟踪' }).waitFor()
    await call({ op: 'labInstall' })
    await click('结束并保存')
    await settle()
    await tabs(dlg)
    await close()

    const pages = [
      'videos',
      'library',
      'discover',
      'mods',
      'space',
      'monitor',
      'startup',
      'vault',
      'history',
      'transfer',
    ]
    for (const [key, id] of pages.entries()) {
      await p.keyboard.press('Alt+' + key)
      await p.locator('.page:not([inert])[data-page="' + id + '"]').waitFor()
      await settle()
      if (id === 'monitor' || id === 'history') {
        const expected = id === 'monitor' ? '软件管理' : '恢复与记录'
        assert.equal(await sidebar.locator('[aria-current="page"]').innerText(), expected)
      }
    }
    for (const key of ['Alt+9', 'Control+,', 'Alt+1', 'Alt+7', 'Alt+6', 'Alt+9']) {
      await p.keyboard.press(key)
      await wait(45)
    }
    await settle()
    for (const key of ['Alt+1', 'Alt+9']) {
      await p.keyboard.press(key)
      await wait(380)
      const visible = await p.locator('nav [aria-current=page]').evaluate((button) => {
        const box = button.getBoundingClientRect()
        const scroller = button.closest('nav').getBoundingClientRect()
        return box.top >= scroller.top - 1 && box.bottom <= scroller.bottom + 1
      })
      assert(visible, 'Keyboard selection must remain visible')
    }
    const report = await p.evaluate(() => window.highlightReport)
    console.log(label, report.frames, 'frames,', switches, 'tab changes, nav', report.baseline)
    assert(report.frames > 50)
    assert.deepEqual(report.errors, {})
  },
  { viewport, motion, nativeScrollbars: true, deviceScaleFactor: small ? 1.25 : 1, redactPaths: true },
)
