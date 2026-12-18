import { describe, expect, it } from 'vitest'
import { feature, historyHash, prepareHistory, validateHistory } from '../../tools/release-notes.mjs'
import history from '../../src/release-notes.json'
import { version } from '../../package.json'

const entry = { version: '0.11.9', date: '2026-12-18', summary: '旧版', items: [['优化', '调整卡片间距。']] }
const last = {
  version: entry.version,
  features: { 视频管理: 'a', 软件管理: 'b' },
  history: historyHash([entry]),
}
const changed = { 视频管理: 'c', 软件管理: 'b' }
const today = '2026-12-19'
const draft = {
  summary: '视频管理',
  items: [
    ['新增', '后台查找视频。'],
    ['修复', '停止后保留结果。'],
  ],
}

describe('offline release history', () => {
  it('has a single, current, ordered entry per release', () => {
    validateHistory(history, version)
    for (const v of ['0.9.0', '0.9.1', '0.10.0', '0.11.0', '0.11.1'])
      expect(history.filter((e) => e.version === v)).toHaveLength(1)
    expect(() => validateHistory([entry, entry], entry.version)).toThrow()
  })
  it('merges and deduplicates notes, without consuming or duplicating them on retry', () => {
    const pending = { ...draft, items: [...draft.items, draft.items[0]] }
    const result = prepareHistory([entry], '0.11.10', last, changed, pending, today)
    expect(result).toEqual([{ version: '0.11.10', date: today, ...draft }, entry])
    validateHistory(result, '0.11.10')
    expect(prepareHistory(result, '0.11.10', last, changed, pending, today)).toEqual(result)
    const released = { version: '0.11.10', history: historyHash(result) }
    expect(prepareHistory(result, '0.11.10', released, changed, {}, '2026-12-21')).toEqual(result)
  })
  it('lists only affected features if no description is available', () => {
    const [next] = prepareHistory([entry], '0.11.10', last, changed, {}, today)
    expect(next.items).toEqual([['更新', '本次调整涉及视频管理。']])
    expect(feature('src/components/GameCard.tsx')).toBe('游戏卡片与详情')
    expect(feature('src-tauri/src/video/search.rs')).toBe('视频扫描与后台任务')
    expect(feature('src/release-notes.json')).toBeUndefined()
  })
  it('rejects empty notes, lost records and unexpected history edits', () => {
    expect(() => prepareHistory([entry], '0.11.10', last, changed, { summary: '遗漏' }, today)).toThrow()
    expect(() => prepareHistory([], '0.11.10', last, changed, {}, today)).toThrow()
    expect(() =>
      prepareHistory([{ ...entry, summary: '改写旧版' }], '0.11.10', last, changed, {}, today),
    ).toThrow()
  })
})
