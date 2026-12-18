// Verify the public rehearsal package, created without access to any host catalogue.
import assert from 'node:assert/strict'
import { copyFile, readFile } from 'node:fs/promises'
import { join, resolve, sep } from 'node:path'
import { tmpdir } from 'node:os'
import { startDriver } from '../support/browser.mjs'
const { call, close } = startDriver()
try {
  const { root } = await call({ op: 'labInfo' })
  assert.match(root, /\\AppZeroLab-[0-9a-f]{32}$/)
  assert.equal(resolve(root, '..'), resolve(tmpdir()))
  const file = 'AppZero-迁移演练.azpack'
  const path = join(root, file)
  await copyFile(resolve('out', 'staging', file), path)
  const query = 'AppZero-Demo-2026'
  const source = await readFile(path)
  const view = await call({ op: 'transferOpen', path, query })
  assert.equal(view.pack.apps.length, 3)
  assert.equal(view.pack.files.length, 3)
  assert(view.pack.apps.every((a) => !a.product))
  assert.equal(view.pack.apps[0].omitted, 1)
  assert(view.targets.every((t) => t.state === 'pending' && t.path === ''))
  assert(view.pack.files.every((f) => f.source.startsWith('E:\\旧电脑示例\\')))
  assert.deepEqual(
    view.pack.files.map((f) => f.kind),
    ['应用配置', '个人资料', '游戏存档'],
  )
  const trial = await call({ op: 'transferMap', id: view.id, name: 'trial', path: root })
  assert(trial.targets.every((t) => t.state === 'new' && t.path.startsWith(root + sep + 'AppZero-试还原-')))
  const rows = await call({
    op: 'transferRestore',
    id: trial.id,
    mode: 'keep',
    ids: view.pack.files.map((f) => f.id),
    query,
    flag: true,
  })
  assert(rows.length === 3 && rows.every((r) => r.ok))
  const [settings, note, save] = await Promise.all(trial.targets.map((t) => readFile(t.path, 'utf8')))
  assert.match(settings, /Theme=Indigo/)
  assert.match(note, /中文文档已经成功还原/)
  assert.match(save, /Checkpoint 3/)
  const history = await call({ op: 'transferProgress', id: trial.id })
  assert.equal(history.length, 3)
  const undone = await call({ op: 'transferUndo', id: trial.id, ids: history.map((r) => r.id) })
  assert.equal(undone.filter((r) => r.ok).length, 3)
  assert.deepEqual(await readFile(path), source)
  console.log(
    'PASS distributed sample, independent manifest, 3/3 verified files, 3/3 trial reversals and intact original',
  )
} finally {
  await close()
}
