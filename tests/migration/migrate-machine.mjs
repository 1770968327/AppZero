// Fresh OS processes, isolated user roots, independent HKCU + database.
// The only input carried from one process to another is the encrypted package.
import assert from 'node:assert/strict'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { join, resolve, sep } from 'node:path'
import { tmpdir } from 'node:os'
import { randomBytes, createHash } from 'node:crypto'
import { startDriver } from '../support/browser.mjs'

const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
const query = randomBytes(24).toString('hex')
async function profile(task) {
  const { call, close } = startDriver()
  let root
  try {
    root = (await call({ op: 'labInfo' })).root
    assert.match(root, /\\AppZeroLab-[a-f0-9]{32}$/)
    assert.equal(resolve(root, '..'), resolve(tmpdir()))
    await task(call, root)
  } finally {
    await close()
  }
  assert(!existsSync(root), 'The isolated old profile must be absent before continuing')
}
let bytes, former
const doc = '白鹭手记 · 第二页\n第十行　17.25%'
const current = '新版文件 · 请保留'
const old = '旧版 · 正文 1.5 ×\n'
const folder = (root, app = 'Prism Studio') => join(root, 'User', 'Local', app)
await profile(async (call, root) => {
  former = root
  await call({ op: 'labInstall' })
  const apps = await call({ op: 'inventory', mode: 'desktop' })
  const ids = ['Prism Studio', 'Tiny Planet'].map((name) => apps.find((a) => a.name === name).id)
  const prism = folder(root)
  await mkdir(folder(root, 'Tiny Planet'), { recursive: true })
  await writeFile(join(folder(root, 'Tiny Planet'), 'settings.ini'), 'deferred=true')
  await writeFile(join(prism, 'settings.ini'), old)
  await writeFile(join(prism, '手记.txt'), doc)
  await writeFile(join(prism, 'field.sav'), 'past')
  await writeFile(join(prism, 'account-token.txt'), 'none')
  await writeFile(join(prism, '私人摘录.txt'), 'never selected')
  await writeFile(join(prism, '使用中.ini'), 'initial')
  const draft = await call({ op: 'transferList', ids })
  assert.equal(draft.apps.length, 2)
  assert(draft.files.some((f) => f.relative === '手记.txt'))
  assert(!draft.files.some((f) => f.relative.includes('account-token')))
  const target = {
    id: draft.id,
    ids: draft.files.filter((f) => f.relative !== '私人摘录.txt').map((f) => f.id),
    mode: 'portable',
    path: root,
  }
  const { binding, error } = await call({ ...target, op: 'transferSpace' })
  assert.equal(error, '')
  await writeFile(join(prism, '使用中.ini'), 'changed after preview')
  const { receipt, failed } = await call({ ...target, op: 'transferWrite', query, extra: binding })
  assert.deepEqual(failed, [draft.files.find((f) => f.relative === '使用中.ini').id])
  assert(receipt.path.startsWith(root + sep))
  bytes = await readFile(receipt.path)
  for (const secret of [root, query, doc, old, 'Prism Studio']) assert(!bytes.includes(secret))
})
const signature = digest(bytes)
await profile(async (call, root) => {
  assert(!existsSync(former))
  assert.notEqual(root, former)
  assert.deepEqual(await call({ op: 'transferHistory' }), [])
  const path = join(root, '独立包.azpack')
  await writeFile(path, bytes, { flag: 'wx' })
  const dest = folder(root)
  const settings = join(dest, 'settings.ini')
  const save = join(dest, 'field.sav')
  const note = join(dest, '手记.txt')
  await writeFile(settings, current)
  await writeFile(save, 'new game progress')
  const open = { op: 'transferOpen', path, query }
  await assert.rejects(call({ ...open, query: 'not the new password' }))
  assert.equal(await readFile(settings, 'utf8'), current)
  let view = await call(open)
  const tiny = view.matches.find((a) => a.name === 'Tiny Planet')
  assert.equal(tiny.status, '等你安装')
  const prism = view.matches.find((a) => a.name === 'Prism Studio')
  assert.equal(prism.status, '匹配')
  const summary = view.pack.apps.find((a) => a.id === prism.owner)
  assert.equal(summary.omitted, 1)
  assert.equal(summary.failures.length, 1)
  assert(summary.failures[0].includes('使用中.ini'))
  assert(!JSON.stringify(view).includes('私人摘录.txt'))
  const report = await call({ op: 'transferReport', path: root, id: view.id })
  assert(report.startsWith(root + sep))
  const details = await readFile(report, 'utf8')
  assert(details.includes('未选 1 项') && details.includes('已选但未备份 1 项'))
  assert(!details.includes('使用中.ini') && !details.includes(former))
  const item = (owner, name) => view.pack.files.find((f) => f.owner === owner && f.relative === name)
  const target = (row) => view.targets.find((t) => t.id === row.id)
  const todo = item(tiny.owner, 'settings.ini')
  assert.equal(target(todo).state, 'pending')
  const config = item(prism.owner, 'settings.ini')
  const selected = item(prism.owner, '手记.txt')
  const game = item(prism.owner, 'field.sav')
  assert.equal(target(config).state, 'conflict')
  assert.equal(target(selected).state, 'new')
  assert.equal(target(selected).path, note)
  assert.equal(target(game).state, 'conflict')
  const run = (rows, mode = 'keep') =>
    call({ op: 'transferRestore', id: view.id, ids: rows.map((f) => f.id), mode, query })
  const [ok] = await run([selected])
  assert.equal(ok.ok, true, ok.message)
  assert.equal(await readFile(note, 'utf8'), doc)
  assert.equal(await readFile(settings, 'utf8'), current)
  assert.equal(await readFile(save, 'utf8'), 'new game progress')
  assert(!existsSync(folder(root, 'Tiny Planet')))
  const [replaced] = await run([config], 'replace')
  assert.equal(replaced.ok, true, replaced.message)
  assert.equal(await readFile(settings, 'utf8'), old)
  await writeFile(note, doc + ' 本机增补')
  const history = await call({ op: 'transferProgress', id: view.id })
  assert.equal(history.filter((h) => h.state === 'ok').length, 2)
  const outcomes = await call({ op: 'transferUndo', id: view.id, ids: history.map((h) => h.id) })
  assert.equal(outcomes.filter((s) => s.ok).length, 1)
  assert.equal(await readFile(note, 'utf8'), doc + ' 本机增补')
  assert.equal(await readFile(settings, 'utf8'), current)
  await call({ op: 'labInstall' })
  view = await call({ op: 'transferMap', id: view.id })
  assert.equal(target(todo).state, 'new')
  const [later] = await run([todo])
  assert.equal(later.ok, true, later.message)
  assert.equal(await readFile(join(folder(root, 'Tiny Planet'), 'settings.ini'), 'utf8'), 'deferred=true')
  assert.equal(digest(await readFile(path)), signature)
  assert.equal(await readFile(save, 'utf8'), 'new game progress')
})
console.log(
  'PASS migration across independent processes, old profile absent, selective restore, deferred install, conflict, undo, changed save and package integrity',
)
