import { describe, expect, it } from 'vitest'
import type { AppInfo, Item, Plan } from '@/lib/types'
import {
  bytes,
  cleanText,
  duration,
  grouped,
  initials,
  leaf,
  locked,
  matches,
  overlap,
  recent,
  selectMainItems,
  toggleItem,
  visible,
} from '@/lib/utils'

const app = {
  name: 'Contour 画室',
  kind: 'desktop',
  publisher: 'Northern Tools',
  location: 'F:\\Apps\\Contour',
  family: '',
  version: '4.1',
  package: '',
  installed: '',
  system: false,
  hidden: false,
  blocked: '',
} as AppInfo
const item = (id: string, path: string, registry = false) => ({ id, path, registry }) as Item

describe('catalogue filtering', () => {
  it('requires all search terms and supports Chinese, versions and directories', () => {
    expect(visible(app, 'desktop', '4.1 画室 north')).toBe(true)
    expect(visible(app, 'store', '画室')).toBe(false)
    expect(visible(app, 'all', 'f:\\apps 4.1')).toBe(true)
    expect(visible(app, 'all', '工具 4.1')).toBe(false)
    expect(matches('  ', '')).toBe(true)
  })
  it('keeps hidden registrations and system entries in their dedicated list', () => {
    for (const x of [{ hidden: true }, { system: true }]) {
      const protectedApp = { ...app, ...x }
      expect(grouped(protectedApp)).toBe(true)
      expect(locked(protectedApp)).toBe(true)
      expect(visible(protectedApp, 'all', '')).toBe(false)
      expect(visible(protectedApp, 'protected', '')).toBe(true)
    }
    expect(locked({ ...app, blocked: '不可移除' })).toBe(true)
  })
  it('distinguishes observed updates from a registry timestamp', () => {
    const a = { ...app, changed: '更新', changedAt: Date.now() - 5 * 86400000 }
    expect(recent(a, 3)).toBe(false)
    expect(recent(a, 7)).toBe(true)
    const approximate = {
      ...app,
      installed: new Date(Date.now() - 86400000).toISOString().slice(0, 10),
      dateSource: 'registry',
    }
    expect(recent(approximate)).toBe(false)
    expect(recent({ ...approximate, dateSource: 'installed' })).toBe(true)
    expect(recent({ ...app, installed: '2100-08-08' })).toBe(false)
  })
})

describe('review checklist', () => {
  const root = item('app', 'C:\\Apps\\Orbit'),
    cache = item('cache', 'c:/apps/orbit/Cache'),
    logs = item('logs', 'c:/apps/orbit/logs')
  const other = item('other', 'C:\\Apps\\Orbit Studio')
  const key = item('key', 'HKCU\\Software\\Orbit', true)
  const plan = { items: [root, cache, logs, other, key] } as Plan
  it('uses case-insensitive Windows boundaries', () => {
    expect(overlap(cache, root)).toBe(true)
    expect(overlap(root, other)).toBe(false)
    expect(overlap(cache, logs)).toBe(false)
    expect(overlap(item('path', key.path), key)).toBe(false)
  })
  it('never leaves an ancestor and descendant checked together', () => {
    let selection = ['app', 'key']
    selection = toggleItem(selection, cache, plan)
    expect(selection.sort()).toEqual(['cache', 'key'])
    selection = toggleItem(selection, logs, plan)
    expect(selection.sort()).toEqual(['cache', 'key', 'logs'])
    selection = toggleItem(selection, root, plan)
    expect(selection.sort()).toEqual(['app', 'key'])
    expect(toggleItem(selection, root, plan)).toEqual(['key'])
  })
  it('selects main items in click order across conflicting paths and registries', () => {
    const rows = [
      root,
      cache,
      logs,
      other,
      key,
      item('alias', 'c:/Apps/orbit/Cache/'),
      item('file', key.path),
    ]
    for (let n = 0; n < rows.length; n++) {
      const items = rows.slice(n).concat(rows.slice(0, n))
      const sequential = items.reduce((s, i) => toggleItem(s, i, { items } as Plan), [] as string[])
      expect(selectMainItems(items)).toEqual(sequential)
    }
    expect(selectMainItems([cache, root, logs])).toEqual(['logs'])
    expect(selectMainItems([])).toEqual([])
  })
  it('keeps all distinct items in a ten-thousand-row selection', () => {
    const items = Array.from({ length: 10000 }, (_, i) => item(String(i), 'F:/Apps/程序-' + i + '/cache'))
    const selected = selectMainItems(items)
    expect(selected).toEqual(items.map((i) => i.id))
    const parent = item('main', 'f:/apps/程序-7')
    const result = toggleItem(selected, parent, { items: [...items, parent] } as Plan)
    expect(result).not.toContain('7')
    expect(result).toContain('70')
    expect(result).toHaveLength(items.length)
  })
  it('is consistent under repeated selection and deselection', () => {
    let selection: string[] = []
    for (let i = 0; i < 90; i++) {
      selection = toggleItem(selection, plan.items[(i * 11 + Math.floor(i / 5)) % 5], plan)
      const items = plan.items.filter((it) => selection.includes(it.id))
      expect(items.length).toBe(selection.length)
      for (let x = 0; x < items.length; x++)
        for (let y = x + 1; y < items.length; y++) expect(overlap(items[x], items[y])).toBe(false)
    }
  })
})

describe('labels and units', () => {
  it('distinguishes unknown sizes and zero allocated bytes', () => {
    expect(bytes(0)).toBe('0 B')
    expect(bytes(0, '未知')).toBe('未知')
    expect(bytes(12976128)).toBe('12.4 MB')
    expect(bytes(1024 ** 4)).toBe('1 TB')
  })
  it('formats names, directories and elapsed time', () => {
    expect(duration(90061000)).toBe('25:01:01')
    expect(leaf('D:\\软件\\画室\\')).toBe('画室')
    expect(initials('美术 画室')).toBe('美')
    expect(initials('Contour Workspace')).toBe('CW')
    expect(cleanText(Error('failed'))).toBe('failed')
  })
})

import { preferences as parsePrefs } from '@/lib/preferences'
describe('offline preferences', () => {
  it('ignores broken settings without enabling optional model access', () => {
    const def = parsePrefs(null)
    expect(def.fontSize).toBe(14)
    expect(parsePrefs([])).toEqual(def)
    expect(
      parsePrefs({
        ai: 'false',
        model: 3,
        theme: [],
        compact: 'true',
        fontSize: '50',
        fontHan: null,
        fontLatin: { name: 'Family"bad' },
      }),
    ).toEqual(def)
  })
  it('retains valid language choices independently and bounds text scale', () => {
    expect(
      parsePrefs({ fontSize: 999, typeface: 'custom', fontHan: { name: '雅黑' }, fontLatin: 'system' }),
    ).toMatchObject({
      fontSize: 18,
      typeface: 'custom',
      fontHan: { name: '雅黑', full: '雅黑' },
      fontLatin: 'system',
    })
    expect(parsePrefs({ fontSize: -1 }).fontSize).toBe(12)
    expect(parsePrefs({ fontSize: NaN }).fontSize).toBe(14)
  })
})
