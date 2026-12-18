// The real UI and a fresh lab database. No system preference or OS font is changed.
import { scenario } from '../support/browser.mjs'
import assert from 'node:assert/strict'
await scenario(
  'font-matrix',
  async ({ p, navigate, btn, click, settle, wait }) => {
    const coverage = []
    const verify = async (size) => {
      await p.evaluate(() => document.fonts.ready)
      const layout = await p.evaluate(() => {
        const clipped = []
        const elements = document.querySelectorAll(
          '.nav-btn, .nav-btn > span, .theme-card, .setting-row, .type-example, .type-size, .row-primary, .library-grid, .sidebar, .tabs, .page-heading, .library-bar, .table-foot',
        )
        for (const el of elements) {
          if (!el.clientWidth) continue
          if (
            el.scrollWidth - el.clientWidth > 2 ||
            (el.scrollHeight - el.clientHeight > 3 &&
              !['scroll', 'auto'].includes(getComputedStyle(el).overflowY))
          )
            clipped.push(
              el.className +
                ' overflow ' +
                [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight].join('/'),
            )
        }
        const settings = document.querySelector('.side-base .nav-btn')?.getBoundingClientRect()
        if (!settings || settings.bottom > innerHeight + 1) clipped.push('settings outside viewport')
        return { base: getComputedStyle(document.body).fontSize, clipped: [...new Set(clipped)] }
      })
      assert.equal(layout.base, size + 'px')
      assert.deepEqual(layout.clipped, [], size + 'px ' + layout.clipped.join(', '))
    }
    for (const family of ['净空圆', '系统字体', '自定义']) {
      await navigate('偏好设置')
      await click(family)
      if (family === '自定义') {
        await p.waitForFunction(() => document.querySelector('[aria-label="中文字体"]').options.length > 3)
        const select = async (name, re) => {
          const sel = p.getByRole('combobox', { name })
          const values = await sel.locator('option').evaluateAll((x) => x.map((o) => o.value))
          await sel.selectOption(values.find((x) => re.test(x)) || values[2])
        }
        await select('中文字体', /微软雅黑|Microsoft YaHei/i)
        await select('英文与数字', /^Arial$/)
        await p.waitForFunction(
          () =>
            [...document.fonts].filter((f) => f.family.startsWith('AZLocal') && f.status === 'loaded')
              .length === 2,
        )
      }
      if (family === '系统字体') {
        await click('深色')
        await p.getByRole('switch', { name: '紧凑列表' }).click()
      }
      for (let size = 12; size <= 18; size++) {
        const range = p.getByRole('slider', { name: '界面字号' })
        await range.focus()
        await p.keyboard.press(size === 12 ? 'Home' : 'ArrowRight')
        assert.equal(await range.inputValue(), String(size))
        await wait(150)
        await verify(size)
        await navigate('软件管理')
        await btn('查看 Prism Studio').waitFor()
        await wait(125)
        await verify(size)
        const rows = await p
          .locator('.app-row')
          .evaluateAll((rows) => rows.map((r) => r.getBoundingClientRect()).map((r) => [r.top, r.bottom]))
        assert(rows.slice(1).every(([top], i) => top >= rows[i][1] - 0.5))
        await navigate('偏好设置')
        coverage.push(family + ' ' + size)
      }
    }
    await click('恢复默认字体')
    await settle()
    await verify(14)
    assert.equal(coverage.length, 21)
    console.log('21 combinations checked across Preferences and Software, 12–18px, 850×480')
  },
  { viewport: { width: 850, height: 480 }, motion: false },
)
