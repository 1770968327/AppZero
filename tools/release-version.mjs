// Only the production build advances the version. The last successful build's
// input digest travels with the source archive, independent of the build PC.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { feature, historyHash, prepareHistory, validateHistory } from './release-notes.mjs'

const root = resolve(import.meta.dirname, '..')
const read = (path) => readFileSync(join(root, path), 'utf8')
const stateFile = 'tools/release-state.json'
const notesFile = 'src/release-notes.json'
const nextFile = 'tools/next-release.json'
const writeJson = (file, data) => writeFileSync(join(root, file), JSON.stringify(data, null, 2) + '\n')
const manifests = ['src-tauri/Cargo.toml', 'src-tauri/tracer/Cargo.toml', 'src-tauri/installer/Cargo.toml']
const configs = ['src-tauri/tauri.conf.json', 'src-tauri/installer/tauri.conf.json']

function fingerprint() {
  const files = [
    'LICENSE',
    'index.html',
    'package.json',
    'pnpm-lock.yaml',
    'vite.config.ts',
    'tsconfig.json',
    'src-tauri/.cargo/config.toml',
    'src-tauri/Cargo.lock',
    'src-tauri/tauri.production.conf.json',
    'src-tauri/build.rs',
    'src-tauri/tracer/build.rs',
    'src-tauri/installer/build.rs',
    ...manifests,
    ...configs,
  ]
  for (const dir of [
    'src',
    'installer',
    'src-tauri/src',
    'src-tauri/icons',
    'src-tauri/capabilities',
    'src-tauri/tracer/src',
    'src-tauri/installer/src',
    'src-tauri/installer/capabilities',
  ]) {
    for (const file of readdirSync(join(root, dir), { recursive: true })) {
      if (/\.(?:rs|tsx?|css|svg|woff2|png|ico|json|toml|html)$/.test(file))
        files.push(dir + '/' + file.replaceAll('\\', '/'))
    }
  }
  const hash = createHash('sha256')
  const groups = new Map()
  for (const file of files.sort()) {
    const content = /\.(?:woff2|png|ico)$/.test(file)
      ? readFileSync(join(root, file))
      : read(file).replaceAll('\r\n', '\n')
    const name = feature(file)
    if (name) {
      if (!groups.has(name)) groups.set(name, createHash('sha256'))
      groups
        .get(name)
        .update(file + '\0')
        .update(content)
        .update('\0')
    }
    hash
      .update(file + '\0')
      .update(content)
      .update('\0')
  }
  const features = Object.fromEntries(Array.from(groups, ([name, value]) => [name, value.digest('hex')]))
  return { digest: hash.digest('hex'), features }
}

function parts(version) {
  const numbers = version.split('.').map(Number)
  assert(
    numbers.length === 3 &&
      numbers.join('.') === version &&
      numbers.every((v, i) => Number.isInteger(v) && v >= 0 && v <= (i === 2 ? 65535 : 255)),
    'Invalid Windows release version: ' + version,
  )
  return numbers
}

export function releaseVersion(version, digest, last) {
  const current = parts(version)
  if (!last) return version
  const previous = parts(last.version)
  const change = current.map((v, i) => v - previous[i]).find(Boolean) || 0
  assert(change >= 0, 'Release version is older than the last published build')
  if (change || digest === last.digest) return version
  current[2]++
  return parts(current.join('.')).join('.')
}

function syncVersion(version, write) {
  const updates = new Map()
  function field(file, pattern, expected = 1) {
    const text = read(file)
    let count = 0
    const result = text.replace(pattern, (_, prefix) => {
      count++
      return prefix + version
    })
    assert.equal(count, expected, 'Unexpected version field in ' + file)
    if (text !== result) updates.set(file, result)
  }
  for (const file of ['package.json', ...configs]) field(file, /^(  "version": ")\d+\.\d+\.\d+(?=")/m)
  // Match only our packages. Unrelated lockfile entries can share the old version.
  for (const file of [...manifests, 'src-tauri/Cargo.lock']) {
    field(
      file,
      /^(name = "appzero(?:-setup|-trace)?"\r?\nversion = ")\d+\.\d+\.\d+(?=")/gm,
      file.endsWith('.lock') ? 3 : 1,
    )
  }
  for (const file of ['README.md', 'docs/README.md']) field(file, /(\*\*)\d+\.\d+\.\d+(?= 预览版)/)
  for (const file of [
    'docs/AppZero-功能核对.md',
    'docs/AppZero-跟踪组件.md',
    'docs/AppZero-迁移与换盘.md',
    'docs/packaging/AppZero-使用说明.txt',
    'docs/reports/AppZero-验收报告.md',
  ]) {
    field(file, /^([^\r\n]*? )\d+\.\d+\.\d+/)
  }
  field('docs/AppZero-重装核对表.html', /(<span>AppZero　)\d+\.\d+\.\d+(?=<\/span>)/)
  if (!write) assert.equal(updates.size, 0, 'Versions differ: ' + [...updates.keys()].join(', '))
  for (const [file, result] of updates) writeFileSync(join(root, file), result)
}

if (import.meta.main) {
  const [mode, expected] = process.argv.slice(2)
  const last = existsSync(join(root, stateFile)) ? JSON.parse(read(stateFile)) : null
  const requested = JSON.parse(read('package.json')).version
  const entries = JSON.parse(read(notesFile))
  const draft = JSON.parse(read(nextFile))
  // The draft is not a reason to bump a release, but must not change during the build.
  const buildId = (digest) => historyHash([digest, draft])
  const { digest, features } = fingerprint()
  if (mode === 'prepare') {
    const version = releaseVersion(requested, digest, last)
    const today = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Asia/Shanghai' }).format(new Date())
    const staged = prepareHistory(entries, version, last, features, draft, today)
    validateHistory(staged, version)
    syncVersion(version, true)
    if (historyHash(staged) !== historyHash(entries)) writeJson(notesFile, staged)
    console.log(buildId(fingerprint().digest))
  } else {
    assert(['check', 'record'].includes(mode))
    syncVersion(requested, false)
    validateHistory(entries, requested)
    assert.equal(
      expected ? buildId(digest) : digest,
      expected || last?.digest,
      'Release inputs changed. Run tools/build.ps1 again.',
    )
    if (mode === 'record') {
      assert(expected)
      writeJson(stateFile, { version: requested, digest, features, history: historyHash(entries) })
      if (last?.version !== requested && Object.keys(draft).length) writeJson(nextFile, {})
    }
  }
}
