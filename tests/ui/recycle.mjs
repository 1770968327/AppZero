// The lab driver serves its own in-memory bin. It cannot touch real deleted items.
import assert from 'node:assert/strict'
import { scenario } from '../support/browser.mjs'

const small = process.argv.includes('--small')
const name = small ? 'recycle-compact' : 'recycle'
await scenario(
  name,
  async ({ p, btn, click, call, ops, wait, settle, menu, shot, confirm, dlg, close, navigate }) => {
    const list = async () => (await call({ op: 'recycleList' })).items
    const alert = p.getByRole('alertdialog')
    const selected = (n) =>
      p
        .locator('.bin-batch')
        .getByText('已选 ' + n + ' 项', { exact: false })
        .waitFor()
    const checkbox = (label) => p.getByRole('checkbox', { name: '选择 ' + label, exact: true })
    const title = '项目草稿.docx'
    const input = p.getByPlaceholder('搜索名称或原位置')
    const verify = async () => {
      await settle()
      const bad = await p.evaluate(() =>
        [
          ...document.querySelectorAll(
            '.library-bar,.tabs,.bin-grid,.bin-grid .app-actions,.column-label,.bin-batch,.bin-foot,.bin-date,.bin-table .vlist,.bin-confirm,.confirm-text,.confirmation,.page-heading,.page',
          ),
        ]
          .filter(
            (e) =>
              e.clientWidth &&
              (e.scrollWidth > e.clientWidth ||
                (e.matches('.confirm-text:has(.bin-confirm)') && e.scrollHeight > e.clientHeight)),
          )
          .map((e) => [e.className, e.scrollWidth - e.clientWidth, e.scrollHeight - e.clientHeight]),
      )
      assert.deepEqual(bad, [])
    }
    assert(!ops.includes('recycleList'))
    await click('批量操作')
    await checkbox('Prism Studio').click()
    await click('回收站')
    await btn('查看 ' + title).waitFor()
    assert.equal(await btn('批量卸载').count(), 0)
    assert.equal((await list()).length, 6)
    await verify()
    await shot(name + '-list')
    await click('查看 ' + title)
    await dlg.getByText('回收站项目').waitFor()
    await close()
    await click('按大小排序')
    assert.match(await p.locator('.bin-grid.app-row').first().innerText(), /旧素材/)
    await click('按删除时间排序')
    await click('筛选回收站')
    await menu('只看文件夹')
    assert.equal(await p.locator('.bin-grid.app-row').count(), 1)
    await click('只看文件夹')
    await p.keyboard.press('Control+k')
    assert.equal(await input.evaluate((el) => el === document.activeElement), true)
    await input.fill('封面')
    await click('批量操作')
    await p.getByRole('checkbox', { name: '选择当前筛选' }).click()
    await selected(2)
    await click('永久删除')
    await alert.getByText('永久删除这 2 项？').waitFor()
    assert.equal(await alert.locator('.bin-confirm bdi').count(), 2)
    assert.match(await alert.innerText(), /F:\\工作区/)
    assert.match(await alert.innerText(), /D:\\作品集/)
    await verify()
    await click('取消', alert)
    assert.equal((await list()).length, 6)
    assert(!ops.includes('recycleApply'))
    await input.fill('旧素材')
    await selected(0)
    assert(await btn('批量恢复').isDisabled())
    await input.clear()
    await checkbox(title).click()
    await checkbox('同名文档.txt').click({ modifiers: ['Shift'] })
    await selected(3)
    await verify()
    await shot(name + '-batch')
    await click('批量恢复')
    await confirm('确认恢复')
    await dlg.getByText('恢复结果').waitFor()
    assert.match(await dlg.innerText(), /同名项目/)
    await click('知道了', dlg)
    await selected(1)
    assert.equal((await list()).length, 4)
    await click('退出多选')
    await click('永久删除 同名文档.txt')
    await confirm('永久删除')
    assert.equal((await list()).length, 3)
    await click('恢复 空白记录.txt')
    await confirm('确认恢复')
    assert.equal((await list()).length, 2)
    await p
      .locator('.app-label')
      .first()
      .click({ modifiers: ['Control'] })
    await selected(1)
    await p.keyboard.press('Escape')
    await click('批量操作')
    await p.keyboard.press('Control+a')
    await selected(2)
    await click('永久删除')
    await shot(name + '-confirm')
    assert(!(await p.locator('.toast').isVisible()), 'previous notification must not cover the confirmation')
    await confirm('永久删除')
    await p.getByText('回收站是空的').waitFor()
    assert.equal((await list()).length, 0)
    await p.keyboard.press('F5')
    await settle()
    await verify()
    await click('全部软件')
    await btn('查看 Prism Studio').waitFor()
    assert.equal(await btn('批量恢复').count(), 0)
    await click('回收站')
    await p.getByText('回收站是空的').waitFor()
    await p.keyboard.press('Control+Tab')
    await btn('商店应用').waitFor()
    await navigate('操作时间线')
    await p.getByText('从回收站永久删除', { exact: true }).first().waitFor()
    const history = (await call({ op: 'history' })).filter((x) => x.kind === 'recycle')
    assert.equal(history.length, 4)
    await p.getByText('从回收站永久删除', { exact: true }).first().click()
    await click('查看回收站', dlg)
    await p.getByText('回收站是空的').waitFor()
    assert(!JSON.stringify(history).includes(title))
    assert(!ops.includes('uninstall') && !ops.includes('vaultAction'))
  },
  {
    viewport: small ? { width: 850, height: 480 } : undefined,
    nativeScrollbars: true,
    deviceScaleFactor: small ? 1.25 : 1,
    redactPaths: true,
  },
)

if (!small)
  await scenario(
    'recycle-external',
    async ({ p, click, btn, call, settle, confirm, dlg, ops }) => {
      await click('回收站')
      await btn('查看 旧素材').waitFor()
      const entries = (await call({ op: 'recycleList' })).items
      const elsewhere = (name) =>
        call({ op: 'recycleApply', mode: 'restore', ids: [entries.find((e) => e.name === name).id] })
      await elsewhere('旧素材')
      await p.evaluate(() => window.dispatchEvent(new Event('focus')))
      await btn('查看 旧素材').waitFor({ state: 'hidden' })
      await click('永久删除 项目草稿.docx')
      await p.getByRole('alertdialog').waitFor()
      await elsewhere('项目草稿.docx')
      await confirm('永久删除')
      await dlg.getByText(/其他窗口处理/).waitFor()
      await click('知道了', dlg)
      await settle()
      assert.equal((await call({ op: 'recycleList' })).items.length, 4)
      assert(ops.filter((op) => op === 'recycleList').length >= 3)
    },
    { nativeScrollbars: true },
  )
await scenario(
  name + '-all',
  async ({ p, click, btn, confirm, call, settle, dlg, ops, shot }) => {
    assert.deepEqual((await p.locator('.library-bar .tab-list button').allTextContents()).slice(2, 5), [
      '商店应用',
      '回收站',
      '绿色软件',
    ])
    await click('回收站')
    await btn('查看 旧素材').waitFor()
    const input = p.getByPlaceholder('搜索名称或原位置')
    const alert = p.getByRole('alertdialog')
    await input.fill('旧素材')
    assert.match(await p.locator('.bin-sync').innerText(), /筛选外的 5 项/)
    await click('清空回收站')
    await alert.getByText('清空回收站？').waitFor()
    await settle()
    assert.equal(await alert.locator('.bin-confirm bdi').count(), 6)
    assert.match(await alert.innerText(), /含筛选外的 5 项/)
    assert.match(await alert.innerText(), /无法撤销/)
    assert(await btn('取消', alert).evaluate((el) => el === document.activeElement))
    await p.keyboard.press('Enter')
    await alert.waitFor({ state: 'hidden' })
    await input.clear()
    await click('清空回收站')
    await shot(name + '-empty-confirm')
    await p.keyboard.press('Escape')
    await alert.waitFor({ state: 'hidden' })
    assert(!ops.includes('recycleApply'))
    assert.equal((await call({ op: 'recycleList' })).items.length, 6)
    await click('全部恢复')
    await alert.getByText('全部恢复到原位置？').waitFor()
    await confirm('确认恢复')
    await dlg.getByText('恢复结果').waitFor()
    assert.match(await dlg.innerText(), /已完成 5 项，共 6 项/)
    assert.match(await dlg.innerText(), /未覆盖/)
    await click('知道了', dlg)
    await btn('查看 同名文档.txt').waitFor()
    await click('清空回收站')
    assert.equal(await alert.locator('.bin-confirm bdi').count(), 1)
    await confirm('确认清空')
    await p.getByText('回收站是空的').waitFor()
    assert(await btn('清空回收站').isDisabled())
    assert(await btn('全部恢复').isDisabled())
    assert.equal((await call({ op: 'recycleList' })).items.length, 0)
  },
  {
    nativeScrollbars: true,
    viewport: small ? { width: 850, height: 480 } : undefined,
    deviceScaleFactor: small ? 1.25 : 1,
  },
)

if (!small)
  await scenario(
    'recycle-batches',
    async ({ p, click, btn, settle, ops, call, confirm, shot }) => {
      // The debug-only Rust fixture uses the same request validation and per-item results as production.
      const seed = (n) => call({ op: 'recycleList', mode: 'samples', extra: String(n) })
      const list = async () => (await call({ op: 'recycleList' })).items
      await seed(1200)
      await click('回收站')
      await btn('查看 测试文件 1.txt').waitFor()
      await click('批量操作')
      await p.getByRole('checkbox', { name: '选择当前筛选' }).click()
      await settle()
      assert.match(await p.locator('.bin-batch').innerText(), /已选 1200 项/)
      assert((await p.locator('.bin-grid.app-row').count()) < 40)
      await click('永久删除')
      const alert = p.getByRole('alertdialog')
      await alert.waitFor()
      await settle()
      const details = alert.locator('.bin-confirm')
      assert.equal(await details.locator('bdi').count(), 500)
      assert.match(await details.locator('bdi').last().innerText(), /测试文件 500\.txt$/)
      assert(
        await details.evaluate(
          (el) => el.scrollWidth === el.clientWidth && el.scrollHeight > el.clientHeight,
        ),
      )
      assert(!(await p.locator('.toast').isVisible()))
      await click('查看下一批', alert)
      assert.match(await details.locator('bdi').first().innerText(), /测试文件 501\.txt$/)
      await click('查看下一批', alert)
      assert.equal(await details.locator('bdi').count(), 200)
      assert.match(await details.locator('bdi').last().innerText(), /测试文件 1200\.txt$/)
      assert(await btn('查看下一批', alert).isDisabled())
      await click('取消', alert)
      await click('退出多选')
      assert(!ops.includes('recycleApply'))
      await click('清空回收站')
      await alert.getByText(/自动分 3 批/).waitFor()
      assert.match(await alert.innerText(), /共 1200 项/)
      await shot('recycle-three-batches')
      // A newly arrived file was never authorized even though the entire list was confirmed.
      await seed(1201)
      await confirm('确认清空')
      await btn('查看 测试文件 1201.txt').waitFor()
      assert.deepEqual(
        (await list()).map((row) => row.name),
        ['测试文件 1201.txt'],
      )
      assert.equal(ops.filter((op) => op === 'recycleApply').length, 3)
      const history = async () => (await call({ op: 'history' })).filter((event) => event.kind === 'recycle')
      const entries = await history()
      assert.equal(entries.length, 3)
      assert.equal(entries.filter((r) => JSON.stringify(r).includes('完成 500 项')).length, 2)
      assert.equal(entries.filter((r) => JSON.stringify(r).includes('完成 200 项')).length, 1)
      for (const n of [500, 501, 1200]) {
        await seed(n)
        await click('刷新回收站 F5')
        await btn('查看 测试文件 1.txt').waitFor()
        const previous = (await history()).length
        if (n === 501) {
          await p.keyboard.press('Control+a')
          await click('批量恢复')
        } else await click('全部恢复')
        await confirm('确认恢复')
        await p.getByText('回收站是空的').waitFor()
        assert.equal((await history()).length - previous, Math.ceil(n / 500))
        assert.equal((await list()).length, 0)
        if (n === 501) await click('退出多选')
      }
    },
    { nativeScrollbars: true, viewport: { width: 850, height: 480 } },
  )

if (!small)
  await scenario(
    'recycle-interruptions',
    async ({ p, click, btn, confirm, call, dlg, ops }) => {
      const seed = (n) => call({ op: 'recycleList', mode: 'samples', extra: String(n) })
      const count = async () => (await call({ op: 'recycleList' })).items.length
      const applies = () => ops.filter((op) => op === 'recycleApply').length
      const prepare = async () => {
        await seed(1200)
        await click('刷新回收站 F5')
        await btn('查看 测试文件 1.txt').waitFor()
      }
      await click('回收站')
      await btn('查看 旧素材').waitFor()
      await prepare()
      await click('全部恢复')
      // Keep one entry. The other 1,199 disappear before processing, across three batches.
      await seed(1)
      await confirm('确认恢复')
      await dlg.getByText('恢复结果').waitFor()
      assert.match(await dlg.innerText(), /已完成 1 项，共 1200 项/)
      assert.equal(await dlg.locator('.bin-confirm bdi').count(), 500)
      await click('查看下一页', dlg)
      await click('查看下一页', dlg)
      assert.equal(await dlg.locator('.bin-confirm bdi').count(), 199)
      await click('知道了', dlg)
      assert.equal(applies(), 3)
      assert.equal(await count(), 0)
      await prepare()
      // Delay the first response until Stop. Then fail the second request of the next task.
      await p.evaluate(() => {
        const api = window.__TAURI_INTERNALS__
        const invoke = api.invoke
        let n = 0,
          release
        const stopping = new Promise((resolve) => {
          release = resolve
        })
        api.invoke = async (cmd, payload) => {
          if (cmd === 'cancel_task') return release()
          if (cmd === 'request' && payload.input.op === 'recycleApply') {
            n++
            if (n === 1) {
              const result = await invoke(cmd, payload)
              await stopping
              return result
            }
            if (n === 3) throw Error('模拟批次中断')
          }
          return invoke(cmd, payload)
        }
      })
      const empty = async () => {
        await click('清空回收站')
        await click('确认清空', p.getByRole('alertdialog'))
      }
      await empty()
      await click('停止操作')
      await dlg.getByText('永久删除已停止').waitFor()
      assert.match(await dlg.innerText(), /已完成 500 项，共 1200 项/)
      await click('知道了', dlg)
      assert.equal(applies(), 4)
      assert.equal(await count(), 700)
      await prepare()
      await empty()
      await dlg.getByText(/模拟批次中断/).waitFor()
      assert.match(await dlg.innerText(), /已完成 500 项，共 1200 项/)
      await click('知道了', dlg)
      assert.equal(applies(), 5)
      assert.equal(await count(), 700)
    },
    { nativeScrollbars: true },
  )
