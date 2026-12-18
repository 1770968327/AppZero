import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { scenario } from '../support/browser.mjs'

// Hold the generated save using a real Windows FileShare.None handle, only
// after review. The other apps must survive and a retry must not duplicate them.
await scenario(
  'migrate-partial',
  async ({ p, call, click, info, settle, navigate, ops }) => {
    assert.equal(resolve(info.root, '..'), resolve(tmpdir()))
    assert.match(info.root, /\\AppZeroLab-[0-9a-f]{32}$/)
    const save = join(info.root, 'User', 'Local', 'Maple Reader', '三城.sav')
    await writeFile(save, 'checkpoint-73', { flag: 'wx' })
    const choose = async (name, region = p) => region.getByRole('checkbox', { name, exact: true }).click()
    await navigate('搬家与备份')
    await p.locator('.azt-option').first().click()
    for (const app of ['Prism Studio', 'Maple Reader', 'Nova Audio']) await choose('选择 ' + app)
    await click('检查资料')
    const search = p.getByPlaceholder('搜索资料或路径')
    for (const app of ['Prism Studio', 'Nova Audio']) {
      await search.fill(app)
      await choose(
        '选择 settings.ini',
        p.locator('.azt-row').filter({ hasText: app }).filter({ hasText: 'settings.ini' }).first(),
      )
    }
    await search.fill('三城.sav')
    await choose('选择 三城.sav')
    await click('清除筛选')
    await p.getByText('已选 3 项', { exact: false }).first().waitFor()
    await click('确认范围')
    await settle()
    const lock = spawn(
      'pwsh.exe',
      [
        '-NoLogo',
        '-NonInteractive',
        '-NoProfile',
        '-Command',
        [
          "$ErrorActionPreference='Stop'",
          '$file=[IO.File]::Open($env:APPZERO_FIXTURE_SAVE,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)',
          "try {[Console]::WriteLine('LOCKED');[Console]::In.ReadLine() | Out-Null} finally {$file.Dispose()}",
        ].join('\n'),
      ],
      { windowsHide: true, env: { ...process.env, APPZERO_FIXTURE_SAVE: save } },
    )
    const ended = once(lock, 'close')
    try {
      const started = await Promise.race([
        once(lock.stdout, 'data').then(([b]) => b.toString().trim()),
        ended.then(() => 'exit'),
      ])
      assert.equal(started, 'LOCKED')
      await assert.rejects(readFile(save))
      await click('创建并校验')
      await p.getByText('部分资料已备份', { exact: true }).waitFor({ timeout: 35000 })
      await p.getByText('1 项未备份', { exact: false }).first().waitFor()
      assert.equal(await p.getByText('备份包校验通过').count(), 0)
    } finally {
      lock.stdin.end('\n')
      assert.equal((await ended)[0], 0)
    }
    const history = () => call({ op: 'transferHistory' })
    const [first] = await history()
    assert(first.local && first.apps === 3 && first.files === 2)
    const original = await readFile(first.path)
    await click('补备遗漏项')
    await p.getByText('已选 1 项', { exact: false }).first().waitFor()
    await search.fill('三城.sav')
    assert(await p.getByRole('checkbox', { name: '选择 三城.sav' }).isChecked())
    await click('确认范围')
    await click('创建并校验')
    await p.getByText('备份包校验通过', { exact: true }).waitFor({ timeout: 35000 })
    const found = await history()
    assert.equal(found.length, 2)
    const second = found.find((r) => r.path !== first.path)
    assert(second.local && second.files === 1)
    assert.deepEqual(await readFile(first.path), original)
    const open = async (path) => (await call({ op: 'transferOpen', path })).pack
    const a = await open(first.path),
      b = await open(second.path)
    assert(a.files.every((f) => f.relative === 'settings.ini'))
    assert.equal(a.apps.find((s) => s.name === 'Maple Reader').failures.length, 1)
    assert.equal(b.files[0].relative, '三城.sav')
    assert.equal(await readFile(save, 'utf8'), 'checkpoint-73')
    assert(!ops.some((o) => ['apply', 'uninstall', 'transferRestore'].includes(o)))
  },
  {
    motion: !process.argv.includes('--reduce'),
    viewport: process.argv.includes('--short') ? { width: 850, height: 480 } : undefined,
  },
)
