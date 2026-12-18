// No npm dependencies. Run from a source checkout or pass --portable <unpacked-dir>.
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { dirname, join, relative, resolve, sep } from 'node:path'
import assert from 'node:assert/strict'

const portable = process.argv[2] === '--portable'
assert(process.argv.length === (portable ? 4 : 2), 'Usage: node tools/check-layout.mjs [--portable <dir>]')
const root = portable ? resolve(process.argv[3]) : resolve(import.meta.dirname, '..')
const read = (file) => readFileSync(join(root, file), 'utf8')
const boundary = '<!-- source-only -->'
const pages = new Map()
let checked = 0

// Match case on Windows too, so relative links also resolve on GitHub.
function requirePath(file) {
  const parts = file.split(sep)
  let dir = root
  for (const part of parts) {
    assert(part && part !== '..' && readdirSync(dir).includes(part), 'Missing or mis-cased path: ' + file)
    dir = join(dir, part)
  }
}

function headings(body) {
  // AppZero's Markdown uses plain Chinese and English ATX headings.
  return new Set(
    Array.from(body.matchAll(/^#{1,6} +(.+)$/gm), ([, title]) =>
      title
        .trim()
        .toLowerCase()
        .replace(/[^\p{L}\p{M}\p{N} _-]/gu, '')
        .replaceAll(' ', '-'),
    ),
  )
}

requirePath('README.md')
requirePath(join('docs', 'README.md'))
for (const file of [
  'README.md',
  ...readdirSync(join(root, 'docs'), { recursive: true })
    .filter((file) => file.endsWith('.md'))
    .map((file) => join('docs', file)),
]) {
  const body = read(file).replace(/^```[^\n]*\n[\s\S]*?^```\s*$/gm, '')
  pages.set(file, { body, ids: headings(body) })
}
for (const [file, { body }] of pages) {
  for (const [, url] of body.matchAll(/\]\(([^)\s]+)\)/g)) {
    if (/^https?:\/\//i.test(url)) continue
    assert(!/^[a-z]+:|^\/|\\/i.test(url), 'Use a local relative link in ' + file + ': ' + url)
    const [link, id] = url.split('#').map(decodeURIComponent)
    const target = link ? relative(root, resolve(root, dirname(file), link)) : file
    requirePath(target)
    if (id) assert(pages.get(target)?.ids.has(id), 'Unknown heading in ' + file + ': ' + url)
    checked++
  }
}
assert.equal(read('README.md').split(boundary).length, portable ? 1 : 2, 'Check the portable README boundary')
if (!portable) {
  for (const file of readdirSync(root))
    assert(!/^AppZero-.+\.(md|pdf|zip|png|mp4)$/i.test(file), 'Move to docs/ or out/: ' + file)
  for (const file of readdirSync(join(root, 'tests')))
    assert(!/\.(ts|mjs|ps1)$/i.test(file), 'Group by test suite: ' + file)
  for (const [, file] of read('tools/test.ps1').matchAll(/(tests[\\/][\w./\\-]+\.(?:mjs|ps1))/g))
    requirePath(file.replace(/[\\/]/g, sep))
  if (existsSync(join(root, 'out'))) {
    for (const file of readdirSync(join(root, 'out'))) {
      assert(
        ['staging', 'previews', 'SHA256SUMS.txt', 'AppZero-Setup-x64.exe'].includes(file) ||
          /^AppZero-.+\.zip$/.test(file),
        'Unexpected top-level output: out/' + file,
      )
    }
  }
}
console.log(
  'PASS ' +
    (portable ? 'portable' : 'source') +
    ' layout, ' +
    pages.size +
    ' Markdown documents, ' +
    checked +
    ' local links',
)
