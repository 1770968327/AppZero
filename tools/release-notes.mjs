import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'

// Store hashes by feature, never workstation paths, source text or commit messages.
const areas = [
  [/^(?:src-tauri\/)?installer\//, '安装程序'],
  [/^src-tauri\/tracer\//, '安装跟踪'],
  [/(?:^|\/)(?:video\/(?:search|ntfs|scan)\.rs|VideoSearch|videoTimer)/i, '视频扫描与后台任务'],
  [/(?:^|\/)(?:game(?:card|frame|tilt|motion|details)|games\/(?:art|cover))/i, '游戏卡片与详情'],
  [/(?:^|\/)video/i, '视频管理'],
  [/(?:^|\/)(?:game|mods|modengine)/i, '游戏与 MOD'],
  [/(?:^|\/)(?:transfer|relocate|migration)/i, '搬家与备份'],
  [/(?:^|\/)(?:vault|history|trail|recycle)/i, '恢复与记录'],
  [/(?:^|\/)(?:startup|running)/i, '启动与后台'],
  [/(?:^|\/)(?:space|volume)/i, '空间分析'],
  [/(?:^|\/)(?:monitor|trace|companion)/i, '安装跟踪'],
  [/(?:^|\/)(?:settings|preferences|typography|font)/i, '偏好设置'],
  [/(?:^|\/)(?:discovery|discover|orphans)/i, '残留扫描'],
  [/(?:^|\/)(?:library|inventory|inspect|execute|plan)/i, '软件管理'],
  [/(?:^|\/)ReleaseNotes/, '更新日志'],
  [/^src\/(?:main\.tsx|style\.css|components\/Sidebar)/, '侧栏与导航'],
]

export function feature(file) {
  if (file === 'src/release-notes.json') return
  if (!/^(?:src\/|installer\/|src-tauri\/(?:src|installer\/src|tracer\/src)\/)/.test(file)) return
  return (
    areas.find(([pattern]) => pattern.test(file))?.[1] || (file.startsWith('src/') ? '应用界面' : '应用核心')
  )
}

export const historyHash = (entries) => createHash('sha256').update(JSON.stringify(entries)).digest('hex')

function notesForChanges(before, after) {
  const changed = Object.keys({ ...before, ...after }).filter((name) => before[name] !== after[name])
  // With no editorial note we can identify affected features, not infer a fix or improvement.
  const names = changed.length ? changed : ['程序构建']
  const summary = names.slice(0, 2).join('、') + (names.length > 2 ? '等模块更新' : '更新')
  return { summary, items: [['更新', '本次调整涉及' + names.join('、') + '。']] }
}

function validateNote(note) {
  const text = (s) => typeof s === 'string' && s.trim().length > 0
  assert(text(note.summary), 'Missing release summary')
  assert(Array.isArray(note.items) && note.items.length, 'Missing release notes')
  for (const item of note.items) {
    assert(
      Array.isArray(item) &&
        item.length === 2 &&
        ['新增', '优化', '修复', '更新'].includes(item[0]) &&
        text(item[1]),
      'Invalid release note',
    )
  }
}

export function validateHistory(entries, version) {
  assert.equal(entries[0]?.version, version, 'Release notes do not match the application')
  for (const [i, entry] of entries.entries()) {
    assert(/^\d+\.\d+\.\d+$/.test(entry.version))
    if (i)
      assert(
        entries[i - 1].version.localeCompare(entry.version, 'en', { numeric: true }) > 0,
        'Duplicate or unordered releases',
      )
    assert(/^\d{4}-\d\d-\d\d$/.test(entry.date), 'Release date missing')
    validateNote(entry)
  }
}

export function prepareHistory(entries, version, last, features, draft, date) {
  const start = last ? entries.findIndex((entry) => entry.version === last.version) : 0
  assert(start >= 0, 'Missing last published release')
  const history = entries.slice(start)
  if (last?.history) assert.equal(historyHash(history), last.history, 'Published release notes were edited')
  if (version === last?.version || (!last && entries[0]?.version === version)) return history
  const note = Object.keys(draft).length ? draft : notesForChanges(last?.features ?? {}, features)
  validateNote(note)
  const items = note.items.filter(
    ([type, text], i) => note.items.findIndex(([t, s]) => t === type && s === text) === i,
  )
  // A failed attempt may have staged this version. Always start from the last verified release.
  return [{ version, date, summary: note.summary, items }, ...history]
}
