// Many real files plus a streamed, incompressible payload. No access to real profiles.
import { startDriver } from '../support/browser.mjs'
import { createHash, randomBytes } from 'node:crypto'
import { mkdir, readFile, writeFile, open, readdir } from 'node:fs/promises'
import { createReadStream } from 'node:fs'
import { resolve, join, sep } from 'node:path'
import { tmpdir } from 'node:os'
import assert from 'node:assert/strict'

async function hashFile(path) {
  const hash = createHash('sha256')
  for await (const bytes of createReadStream(path)) hash.update(bytes)
  return hash.digest('hex')
}
const { call, close } = startDriver()
const extended = process.argv.includes('--extended')
const metrics = { small: extended ? 4096 : 768, streamMiB: extended ? 512 : 16, overlap: 2 }
const phase = (value) => {
  if (extended) console.log('Extended batch · ' + value)
}
const now = () => Math.round(performance.now())
const key = randomBytes(24).toString('hex')
try {
  const { root } = await call({ op: 'labInfo' })
  assert.match(root, /\\AppZeroLab-[0-9a-f]{32}$/)
  assert.equal(resolve(root, '..'), resolve(tmpdir()))
  const source = join(root, '素材库'),
    target = join(root, '接收区')
  await mkdir(source)
  await mkdir(target)
  const stream = join(source, '离线工程数据.bin')
  const out = await open(stream, 'wx')
  try {
    for (let i = 0; i < metrics.streamMiB; i++) await out.writeFile(randomBytes(1024 * 1024))
  } finally {
    await out.close()
  }
  const bulk = await hashFile(stream)
  for (let group = 0; group < metrics.small / 32; group++) {
    const dir = join(source, '项目 ' + group)
    await mkdir(dir)
    await Promise.all(
      Array.from({ length: 32 }, (_, i) =>
        writeFile(join(dir, '文档 ' + i + '.txt'), '快照 ' + group + ' / ' + i + '\n'),
      ),
    )
  }
  phase('fixtures ready')
  const start = now()
  const draft = await call({ op: 'transferList', paths: [source, join(source, '项目 1'), stream] })
  assert.equal(draft.files.length, metrics.small + 1)
  const selected = draft.files.map((f) => f.id)
  const dest = { path: root, id: draft.id, mode: 'portable', ids: selected }
  const preview = await call({ ...dest, op: 'transferSpace' })
  assert.equal(preview.error, '')
  phase('preview complete')
  const captured = now()
  const { receipt, failed } = await call({ ...dest, op: 'transferWrite', extra: preview.binding, query: key })
  assert.equal(failed.length, 0)
  assert(receipt.path.startsWith(root + sep))
  metrics.packBytes = receipt.bytes
  const digest = await hashFile(receipt.path)
  phase('capture complete')
  const packed = now()
  const opened = await call({ op: 'transferOpen', path: receipt.path, query: key })
  const view = await call({ op: 'transferMap', id: opened.id, name: 'trial', path: target })
  assert.equal(view.targets.length, draft.files.length)
  assert(view.targets.every((t) => t.state === 'new' && t.path.startsWith(target + sep)))
  phase('reopened and verified')
  const read = now()
  const success = await call({ op: 'transferRestore', id: view.id, query: key, mode: 'keep', ids: selected })
  phase('restored')
  const restored = now()
  assert.equal(success.length, selected.length)
  assert(
    success.every((s) => s.ok),
    success.find((s) => !s.ok)?.message,
  )
  const rows = await call({ op: 'transferProgress', id: view.id })
  assert.equal(rows.length, selected.length)
  assert(rows.every((e) => e.state === 'ok'))
  const marked = await call({ op: 'transferMap', id: view.id })
  assert(marked.targets.every((e) => e.state === 'same'))
  const big = view.targets.find((t) => t.path.endsWith('工程数据.bin'))
  assert.equal(await hashFile(big.path), bulk)
  assert.equal(digest, await hashFile(receipt.path))
  for (const t of view.targets.filter((t) => t.path.endsWith('.txt'))) {
    const [, group, id] = t.path.match(/项目 (\d+)\\文档 (\d+)\.txt$/)
    assert.equal(await readFile(t.path, 'utf8'), '快照 ' + group + ' / ' + id + '\n')
  }
  assert(!(await readdir(root, { recursive: true })).some((name) => name.endsWith('.aztmp')))
  Object.assign(metrics, {
    scanMs: captured - start,
    writeVerifyMs: packed - captured,
    openCompareMs: read - packed,
    restoreMs: restored - read,
    checkMs: now() - restored,
  })
  console.log('PASS batch migration', JSON.stringify(metrics))
} finally {
  await close()
}
