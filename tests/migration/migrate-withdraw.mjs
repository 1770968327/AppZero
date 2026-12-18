import assert from 'node:assert/strict'
import { readFile, readdir, writeFile, mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { randomBytes } from 'node:crypto'
import { scenario } from '../support/browser.mjs'

// Reopen a completed package in a fresh UI, undo it from the journal, retain an
// edited document, and inspect failures without rendering every result at once.
await scenario(
  'migrate-withdraw',
  async ({ p, info, call, confirm, click, requests, dlg, settle }) => {
    const source = join(info.root, '工程文档')
    await mkdir(source)
    const docs = Array.from({ length: 85 }, (_, i) => '记录' + String(i).padStart(3, '0') + '.txt')
    await Promise.all(docs.map((d, i) => writeFile(join(source, d), '原始 ' + i)))
    const draft = await call({ op: 'transferList', paths: [source] })
    assert.equal(draft.files.length, 85)
    const query = randomBytes(20).toString('hex')
    const ids = draft.files.map((f) => f.id)
    const request = { id: draft.id, mode: 'portable', path: info.root, ids, query }
    const preview = await call({ ...request, op: 'transferSpace' })
    const { receipt, failed } = await call({ ...request, op: 'transferWrite', extra: preview.binding })
    assert.deepEqual(failed, [])
    const opened = await call({ op: 'transferOpen', path: receipt.path, query })
    const view = await call({ op: 'transferMap', id: opened.id, name: 'trial', path: info.root })
    assert.equal(view.targets.length, 85)
    const result = await call({ op: 'transferRestore', id: view.id, query, mode: 'keep', ids })
    assert(result.every((r) => r.ok) && result.length === 85)
    const changed = view.targets.find((t) => t.path.endsWith(docs[67])).path
    await writeFile(changed, '本地更新，必须保留')
    await call({ op: 'transferClear' })
    requests.push(receipt.path)
    await p.keyboard.press('Control+o')
    await p.getByLabel('迁移包密码').fill(query)
    await click('验证并打开')
    await dlg.getByText('匹配与路径', { exact: true }).waitFor({ timeout: 30000 })
    await click('查看资料', dlg)
    await click('本机恢复记录与撤回')
    await dlg.getByText('可选 85 / 85 条', { exact: true }).waitFor()
    await dlg.getByRole('checkbox', { name: '选择筛选内可撤回记录' }).click()
    await click('撤回所选 · 85', dlg)
    await confirm('确认撤回')
    await p.locator('.outcome-list').waitFor({ timeout: 45000 })
    const rows = dlg.locator('.queue-item')
    assert.equal(await rows.count(), 40)
    await click('下一页', dlg)
    await click('下一页', dlg)
    assert.equal(await rows.count(), 5)
    await click('上一页', dlg)
    await dlg.getByRole('checkbox', { name: '仅未完成' }).click()
    assert.equal(await rows.count(), 1)
    assert((await rows.innerText()).includes(docs[67]))
    await dlg.getByRole('checkbox', { name: '仅未完成' }).click()
    await dlg.getByPlaceholder('搜索名称或结果').fill(docs[1])
    assert.equal(await rows.count(), 1)
    assert((await rows.innerText()).includes(docs[1]))
    await click('完成', dlg)
    await settle()
    await click('本机恢复记录与撤回')
    await dlg.getByText('可选 1 / 85 条', { exact: true }).waitFor()
    assert.equal(await readFile(changed, 'utf8'), '本地更新，必须保留')
    const history = (await readdir(info.root, { recursive: true })).filter((s) =>
      s.startsWith('AppZero-试还原-'),
    )
    assert.equal(history.filter((s) => s.includes('.azundo')).length, 84)
    assert.equal(history.filter((s) => s.endsWith('.txt')).length, 1)
    for (const [i, d] of docs.entries()) assert.equal(await readFile(join(source, d), 'utf8'), '原始 ' + i)
  },
  {
    motion: !process.argv.includes('--reduce'),
    viewport: process.argv.includes('--short') ? { width: 850, height: 480 } : undefined,
  },
)
