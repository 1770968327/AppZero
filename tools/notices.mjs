// Pull license texts from the versions actually present in the workspace lock files.
import { execSync, execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, mkdirSync, writeFileSync, existsSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { createHash } from 'node:crypto'
const opt = { windowsHide: true, maxBuffer: 48 * 1024 * 1024, encoding: 'utf8' }
const get = (f) =>
  readFileSync(f, 'utf8')
    .replace(/^\uFEFF/, '')
    .replace(/\r\n/g, '\n')
    .trim()
const texts = new Map(),
  packages = new Map()
function license(content) {
  const hash = createHash('sha256').update(content).digest('hex')
  if (!texts.has(hash)) texts.set(hash, { id: 'L' + String(texts.size + 1).padStart(3, '0'), content })
  return texts.get(hash).id
}
function record(id, spdx, url, dir, explicit = []) {
  if (packages.has(id)) return
  const paths = dir
    ? readdirSync(dir, { withFileTypes: true })
        .filter(
          (e) =>
            e.isFile() && /^(licen[sc]e|unlicen[sc]e|notice|copyright|copying|ofl)(?:[._-]|$)/i.test(e.name),
        )
        .map((e) => join(dir, e.name))
    : []
  const refs = [
    ...new Set(
      [...paths, ...explicit]
        .filter((p) => p && existsSync(p))
        .map(get)
        .filter((s) => s.length > 40)
        .map(license),
    ),
  ]
  packages.set(id, { spdx, url, refs })
}
record('shadcn/ui · alert-dialog, button, checkbox, input', 'MIT', 'https://github.com/shadcn-ui/ui', null, [
  'licenses/shadcn-ui.txt',
])
record(
  'AppZero Round · LXGW 975 Yuan SC / Nunito',
  'OFL-1.1',
  'https://github.com/lxgw/975Yuan , https://github.com/google/fonts/tree/main/ofl/nunito',
  null,
  ['src/fonts/OFL-975Yuan.txt', 'src/fonts/OFL-Nunito.txt'],
)
const [root] = JSON.parse(execSync('pnpm.cmd list --prod --depth Infinity --json', opt))
function addJs(deps = {}) {
  for (const pkg of Object.values(deps)) {
    if (!pkg.path) continue
    const pack = JSON.parse(get(join(pkg.path, 'package.json')))
    const id = 'npm · ' + pack.name + ' ' + pack.version
    if (packages.has(id)) continue
    record(
      id,
      pack.license?.type || pack.license || '',
      'https://www.npmjs.com/package/' + pack.name + '/v/' + pack.version,
      pkg.path,
    )
    addJs(pkg.dependencies)
    addJs(pkg.optionalDependencies)
  }
}
addJs(root.dependencies)
const cargo = (...args) =>
  execFileSync('cargo', [...args, '--locked', '--offline'], { ...opt, cwd: resolve('src-tauri') })
const meta = JSON.parse(
  cargo('metadata', '--filter-platform', 'x86_64-pc-windows-msvc', '--format-version', '1'),
)
const tree = new Set(
  cargo('tree', '--edges', 'normal', '--prefix', 'none', '--format', '{p}')
    .split(/\r?\n/g)
    .map((s) => s.split(' (')[0]),
)
for (const pkg of meta.packages) {
  if (!tree.has(pkg.name + ' v' + pkg.version) || ['appzero', 'appzero-trace'].includes(pkg.name)) continue
  const dir = dirname(pkg.manifest_path)
  const explicit = pkg.license_file ? [resolve(dir, pkg.license_file)] : []
  if (pkg.name.startsWith('webview2-com')) explicit.push('licenses/webview2-rs.txt')
  if (['age', 'age-core'].includes(pkg.name)) explicit.push('licenses/rage.txt')
  if (['fluent-langneg', 'intl_pluralrules', 'cookie-factory'].includes(pkg.name))
    explicit.push('licenses/' + pkg.name + '.txt')
  if (pkg.name === 'io_tee') {
    // io_tee 0.1.1 offers Apache-2.0 OR MIT. Its repository ships the grant in README only.
    const sha = meta.packages.find((p) => p.name === 'sha2' && p.version.startsWith('0.10.'))
    explicit.push(join(dirname(sha.manifest_path), 'LICENSE-APACHE'))
  }
  if (pkg.name === 'alloc-stdlib') explicit.push('licenses/alloc-stdlib.txt')
  if (pkg.name === 'selectors')
    explicit.push(join(dirname(meta.packages.find((p) => p.name === 'cssparser').manifest_path), 'LICENSE'))
  record(
    'Rust · ' + pkg.name + ' ' + pkg.version,
    pkg.license,
    'https://crates.io/crates/' + pkg.name + '/' + pkg.version,
    dir,
    explicit,
  )
}
const missing = [...packages].filter(([, d]) => !d.refs.length)
console.log('Notices', packages.size, 'texts', texts.size, 'without local text', missing.length)
if (missing.length)
  throw Error('Missing licenses: ' + missing.map(([id, d]) => id + ' (' + d.spdx + ')').join(', '))
const appLicense = get('LICENSE')
// the-shop/mitnc LICENSE (blob 52c7eee9), with the AppZero copyright line.
const appLicenseHash = 'd582e9f3f6a4821ac99dc8ad5d5a026d154f025363bb86fb138ad059a49fca60'
if (createHash('sha256').update(appLicense).digest('hex') !== appLicenseHash)
  throw Error('AppZero MITNC-1.0 license is missing or changed. Check LICENSE before packaging.')
const heading = `AppZero · 净空  ${root.version}
AppZero 原创部分许可 / License for original AppZero materials
对应版本源码 / Corresponding source and build scripts
https://github.com/1770968327/AppZero/releases/tag/v${root.version}

${appLicense}

Third-party software notices / 第三方授权

随包资源和运行依赖的授权与版权声明列在下方，重复的许可文本按编号合并。
字体授权也可以在偏好设置的字体预览中查看。系统 WebView2 Runtime 由 Windows 环境提供。
依赖来源由项目锁文件和下列精确版本确定。下面列出的 Rust crate 均使用上游代码，未经修改。
For components covered by MPL-2.0, the source of each unmodified component is
available through its version-specific crates.io link below (Download). Direct downloads:
${[...packages]
  .filter(([, d]) => d.spdx === 'MPL-2.0')
  .map(([id, d]) => id + '  ' + d.url.replace('/crates/', '/api/v1/crates/') + '/download')
  .join('\n')}
`
const catalogue = [...packages]
  .sort(([a], [b]) => a.localeCompare(b, 'en'))
  .map(([id, d]) => [id + '   [' + d.spdx + ']   ' + d.refs.join(' '), d.url].join('\n'))
  .join('\n\n')
const full = [...texts.values()]
  .map(({ id, content }) => '========== ' + id + ' ==========\n\n' + content)
  .join('\n\n')
mkdirSync('out/staging', { recursive: true })
writeFileSync(
  'out/staging/THIRD-PARTY-NOTICES.txt',
  '\ufeff' + [heading, catalogue, full, ''].join('\n\n').replaceAll('\n', '\r\n'),
)
