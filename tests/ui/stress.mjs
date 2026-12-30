import { scenario } from '../support/browser.mjs'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'
const syntheticRows = 10000
const metrics = {
  syntheticRows,
  scenario: 'React rendering, headless Edge, lab data augmented in the local test transport',
}

// Compare the first visit and a repeat on the same display. Report elapsed
// times rather than imposing a frame budget on different devices or CI hosts.
async function measureNavigation() {
  const routes = [
    ['2', 'discover'],
    ['3', 'mods'],
    ['0', 'videos'],
    ['4', 'space'],
    ['6', 'startup'],
    ['7', 'vault'],
    ['8', 'history'],
    ['9', 'transfer'],
    [',', 'settings'],
    ['5', 'monitor'],
    ['1', 'library'],
  ]
  const timings = []
  const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(performance.now())))
  for (const visit of ['first', 'repeat']) {
    for (const [key, page] of routes) {
      const started = await frame()
      window.dispatchEvent(
        new KeyboardEvent('keydown', {
          key,
          altKey: key !== ',',
          ctrlKey: key === ',',
          bubbles: true,
          cancelable: true,
        }),
      )
      let last = started,
        longest = 0,
        heading
      do {
        const now = await frame()
        longest = Math.max(longest, now - last)
        last = now
        if (
          heading === undefined &&
          document.querySelector('.page:not([inert])[data-page="' + page + '"] h1')
        )
          heading = now - started
        if (heading === undefined && now - started > 5000) throw Error('Page did not open: ' + page)
      } while (last - started < 630 || heading === undefined)
      timings.push({ visit, page, headingMs: Math.round(heading), maxGapMs: Math.round(longest) })
    }
  }
  return timings
}

await scenario(
  'stress',
  async ({ p, btn, click, wait, settle, shot, menu, dlg, confirm, close, ops, navigate }) => {
    p.setDefaultTimeout(15000)
    await p.waitForFunction(
      () => document.querySelector('.vlist>div').getBoundingClientRect().height >= 630000,
    )
    metrics.firstRowsMs = Math.round(await p.evaluate(() => performance.now()))
    const count = () => p.locator('.app-row').count()
    metrics.initialRows = await count()
    assert(metrics.initialRows < 35)
    metrics.navigation = await p.evaluate(measureNavigation)
    await btn('查看 Prism Studio').waitFor()
    const field = p.getByPlaceholder('搜索名称、发布者或路径')
    const searches = []
    for (const n of ['09817', '02612', '04102', '10000', '00005']) {
      const start = performance.now()
      await field.fill('Zeta Mock ' + n)
      await btn('查看 Zeta Mock ' + n).waitFor()
      await p.waitForFunction(() => document.querySelectorAll('.app-row').length === 1)
      searches.push(Math.round(performance.now() - start))
      await field.fill('')
      await btn('查看 Prism Studio').waitFor()
    }
    metrics.searchMs = searches
    const start = performance.now()
    await click('按占用大小排序')
    await p.waitForFunction(() =>
      Array.from(document.querySelectorAll('.app-row strong')).find(
        (el) => el.textContent === 'Zeta Mock 10000',
      ),
    )
    metrics.sortMs = Math.round(performance.now() - start)
    await click('按应用名称排序')
    await btn('查看 Prism Studio').waitFor()
    await wait(350)
    metrics.scroll = await p.evaluate(async () => {
      const el = document.querySelector('.vlist'),
        samples = []
      let time = performance.now(),
        maxRows = 0
      for (let frame = 0; frame < 90; frame++) {
        el.scrollTop = ((el.scrollHeight - el.clientHeight) * frame) / 89
        await new Promise(requestAnimationFrame)
        const end = performance.now()
        samples.push(end - time)
        time = end
        maxRows = Math.max(maxRows, document.querySelectorAll('.app-row').length)
      }
      samples.sort((a, b) => a - b)
      return {
        maxRows,
        medianMs: Math.round(samples[45]),
        p95Ms: Math.round(samples[85]),
        maxMs: Math.round(samples[89]),
      }
    })
    await btn('查看 Zeta Mock 10000').waitFor()
    assert(metrics.scroll.maxRows <= 35)
    await click('批量操作')
    const all = p.getByRole('checkbox', { name: '选择当前筛选' })
    await all.click()
    await p.locator('.batch-bar').filter({ hasText: '500' }).waitFor()
    await shot('stress-table')
    await all.click()
    await p.waitForFunction(
      () =>
        !document.querySelector('.batch-bar') ||
        document.querySelector('.batch-bar').innerText.includes('已选 0 款'),
    )
    metrics.heapMiB = await p.evaluate(() => Math.round(performance.memory.usedJSHeapSize / 1048576))
    await p.keyboard.press('Escape')
    await settle()
    await field.fill('Prism Studio')
    await click('Prism Studio 更多操作')
    await menu('强制移除')
    await dlg.getByText('10000 项', { exact: false }).first().waitFor()
    const footer = dlg.locator('.modal-foot strong')
    const select = btn('选择可隔离的主项', dlg)
    const tick = performance.now()
    await select.click()
    await p.waitForFunction(() =>
      document.querySelector('.modal-foot strong')?.innerText.includes('隔离 10000 项'),
    )
    metrics.selectAllPreviewMs = Math.round(performance.now() - tick)
    metrics.renderedPreviewRows = await p.locator('.plan-item').count()
    assert(metrics.renderedPreviewRows < 30)
    assert.match(await footer.innerText(), /39.1 MB/)
    const query = p.getByPlaceholder('筛选路径和类型')
    await query.fill('未命中')
    assert(await select.isDisabled())
    assert.match(await footer.innerText(), /10000 项/)
    await query.fill('程序-7777')
    await select.click()
    assert.match(await footer.innerText(), /隔离 1 项/)
    await click('隔离所选')
    await p.getByRole('alertdialog').getByText('程序-7777', { exact: false }).waitFor()
    await confirm('取消')
    await close()
    assert(!ops.includes('apply'))
    await navigate('搬家与备份')
    await p.locator('.azt-hero').click()
    await p.getByRole('checkbox', { name: '选择 Prism Studio', exact: true }).click()
    await click('检查资料')
    await p.getByText('可选 10000 / 10000', { exact: true }).waitFor()
    const target = p.getByRole('checkbox', { name: '选择当前可用资料', exact: true })
    const migrationStart = performance.now()
    await target.click()
    await p.getByText('已选 10000 项', { exact: false }).first().waitFor()
    metrics.selectMigrationMs = Math.round(performance.now() - migrationStart)
    metrics.visibleMigrationRows = await p.locator('.azt-rows .azt-row').count()
    assert(metrics.visibleMigrationRows > 0 && metrics.visibleMigrationRows < 36)
    const find = p.getByPlaceholder('搜索资料或路径')
    await find.fill('预设 9723.json')
    await p.getByText('可选 1 / 1', { exact: true }).waitFor()
    await target.click()
    await p.getByText('已选 9999 项', { exact: false }).first().waitFor()
    await click('筛选外已选 9999')
    await p.getByText('可选 9999 / 9999', { exact: true }).waitFor()
    await click('清除筛选')
    await p.getByText('可选 10000 / 10000', { exact: true }).waitFor()
    await shot('stress-migration')
    assert(!ops.includes('transferWrite') && !ops.includes('transferRestore'))
    await mkdir('.checks/reports', { recursive: true })
    await writeFile(resolve('.checks/reports/stress.json'), JSON.stringify(metrics, null, 2))
    console.log(JSON.stringify(metrics))
  },
  { syntheticRows },
)
