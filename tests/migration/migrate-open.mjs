import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { scenario } from '../support/browser.mjs'

// Ctrl+O and native drops share inspectDrop; a launch must never restore automatically.
await scenario('open-backup', async ({ p, info, ops, click, confirm, requests, call, dlg }) => {
  const query = 'local test application 57'
  const src = join(info.root, '带走的资料.txt')
  await writeFile(src, '中文内容')
  const draft = await call({ op: 'transferList', paths: [src] })
  const request = {
    id: draft.id,
    mode: 'portable',
    path: info.root,
    query,
    ids: draft.files.map((f) => f.id),
  }
  const { binding } = await call({ ...request, op: 'transferSpace' })
  const { receipt } = await call({ ...request, op: 'transferWrite', extra: binding })
  const local = join(info.root, '其他备份.AZLOCAL')
  const choose = async (file) => {
    requests.push(file)
    await p.keyboard.press('Control+o')
  }
  await choose(receipt.path)
  await p.getByText('打开备份', { exact: true }).waitFor()
  await p.locator('.azt-picker').filter({ hasText: receipt.path }).waitFor()
  assert(!ops.includes('transferOpen'))
  await choose(local)
  await confirm('取消')
  await p.locator('.azt-picker').filter({ hasText: receipt.path }).waitFor()
  await p.getByLabel('迁移包密码').fill(query)
  await click('验证并打开')
  await dlg.getByText('匹配与路径', { exact: true }).waitFor({ timeout: 30000 })
  await click('查看资料', dlg)
  await p.getByText('带走的资料.txt', { exact: true }).first().waitFor()
  await choose(local)
  await confirm('继续打开')
  await p.locator('.azt-picker').filter({ hasText: local }).waitFor()
  assert.equal(await p.getByLabel('迁移包密码').count(), 0)
  assert.equal(ops.filter((op) => op === 'transferOpen').length, 1)
  assert(!ops.includes('transferRestore'))
  assert.equal(await readFile(src, 'utf8'), '中文内容')
})
