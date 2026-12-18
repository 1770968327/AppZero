import assert from 'node:assert/strict'
import { copyFile, readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { scenario } from '../support/browser.mjs'

// Use the actual exported sample with a clean native fixture. Paths in the UI
// point at the alias used by browser.mjs, never the host user's profile.
await scenario(
  'migration-guide',
  async ({ p, info, click, confirm, dlg, requests, shot, settle, navigate }) => {
    const name = 'AppZero-迁移演练.azpack'
    const original = await readFile(join('out', 'staging', name))
    await copyFile(join('out', 'staging', name), join(info.root, name))
    const select = async (name, root = p) => root.getByRole('checkbox', { name, exact: true }).click()
    const capture = async (suffix) => {
      await settle()
      await p.mouse.move(3, 3)
      assert(!(await p.locator('body').innerText()).includes(info.root))
      await shot('guide-' + suffix)
    }
    await navigate('搬家与备份')
    await capture('home')
    requests.push('D:\\演示\\' + name)
    await p.keyboard.press('Control+o')
    await confirm('继续打开')
    await p.locator('.azt-picker').filter({ hasText: name }).waitFor()
    await p.getByLabel('迁移包密码').fill('AppZero-Demo-2026')
    await p.getByLabel('迁移包密码').blur()
    await capture('open')
    await click('验证并打开')
    await dlg.getByText('匹配与路径', { exact: true }).waitFor({ timeout: 30000 })
    await capture('match')
    await click('查看资料', dlg)
    await capture('files')
    requests.push('D:\\演示')
    await click('试还原')
    await confirm('选择试还原位置')
    await select('选择当前可用资料')
    await capture('trial')
    await click('试还原所选')
    await confirm('确认恢复存档')
    await confirm('确认恢复')
    await p.getByText('试还原 · 已核验 3 / 3 项').waitFor({ timeout: 35000 })
    await capture('verified')
    const list = async () =>
      (await readdir(info.root, { recursive: true })).filter((s) => s.startsWith('AppZero-试还原-'))
    const files = await list()
    const names = ['settings.ini', '海边日记.txt', '旅行进度.sav']
    for (const [i, target] of names.entries()) {
      const file = files.find((s) => s.endsWith(target))
      assert(file)
      assert(
        (await readFile(join(info.root, file), 'utf8')).includes(
          ['Theme=Indigo', '中文文档已经成功还原', 'Checkpoint 3'][i],
        ),
      )
    }
    await click('退出试还原')
    await click('本机恢复记录与撤回')
    const input = dlg.getByPlaceholder('搜索名称、路径或状态')
    assert((await input.boundingBox()).width > 130)
    await input.fill('练习资料')
    await select('选择筛选内可撤回记录', dlg)
    await dlg.getByText('撤回所选 · 2', { exact: true }).waitFor()
    await input.fill('settings.ini')
    await click('撤回所选 · 2', dlg)
    await p.getByRole('alertdialog').getByText('包括筛选外的 2 条', { exact: false }).waitFor()
    await confirm('取消')
    await click('筛选外已选 2', dlg)
    await select('撤回 settings.ini', dlg)
    await click('取消选择', dlg)
    await select('选择筛选内可撤回记录', dlg)
    await capture('undo')
    await click('撤回所选 · 3')
    await confirm('确认撤回')
    await p.locator('.outcome-list').waitFor()
    assert.equal(await dlg.locator('.queue-item').count(), 3)
    assert.equal(await dlg.locator('.queue-item .warn-text').count(), 0)
    const after = await list()
    assert.equal(after.filter((s) => s.includes('.azundo')).length, 3)
    assert(!after.some((s) => names.some((n) => s.endsWith(n))))
    assert.deepEqual(await readFile(join(info.root, name)), original)
  },
  {
    redactPaths: true,
    motion: !process.argv.includes('--reduce'),
    viewport: process.argv.includes('--short') ? { width: 850, height: 480 } : undefined,
  },
)
