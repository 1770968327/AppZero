import { describe, it, expect } from 'vitest'
import { branches, groupFor, impacts, shared } from '@/lib/evidence'
import { canWrite, listText, toggleSet, type Review, type Destination } from '@/lib/transfer'
import type { Plan, ReferenceLink } from '@/lib/types'

const reference = (
  app: string,
  level: ReferenceLink['level'] = 'candidate',
  path = 'C:\\Tools\\Kit',
): ReferenceLink => ({
  item: 'shared',
  app,
  name: app,
  level,
  source: 'record-' + app,
  path,
  relation: '安装位置',
})
const sharedPlan = {
  apps: ['A', 'B', 'C'].map((id) => ({ id, name: id })),
  items: [
    {
      id: 'shared',
      appId: 'A',
      appName: 'A',
      kind: 'install',
      path: 'C:\\Tools\\Kit',
      accounted: 500,
      blocked: '共享保护',
    },
    {
      id: 'second',
      appId: 'B',
      appName: 'B',
      kind: 'save',
      path: 'F:\\Saves\\User',
      accounted: 25,
      blocked: '存档',
    },
  ],
  links: [reference('B'), reference('C'), reference('D', 'opener'), reference('E', 'history')],
} as unknown as Plan

describe('影响模拟', () => {
  it('A、B 同批时保留其他使用者，B 退出批次或失败后重新列入', () => {
    const calculate = (...ids: string[]) => impacts(sharedPlan, new Set(ids))
    expect(calculate('A').map((g) => g.name)).toEqual(['B', 'C'])
    expect(calculate('A', 'B').map((g) => g.name)).toEqual(['C', 'B'])
    expect(calculate('A', 'B').find((g) => g.name === 'B')?.kind).toBe('批次内共用')
    expect(calculate('A').find((g) => g.name === 'B')?.kind).toBe('可能关联')
    expect(
      calculate('B')
        .map((g) => g.name)
        .sort(),
    ).toEqual(['A', 'C'])
    expect(calculate()).toEqual([])
    expect(impacts(sharedPlan, new Set(['A']), new Set(['second']))).toEqual([])
    expect(branches(sharedPlan).map(groupFor)).toEqual(['程序文件', '个人资料'])
    expect(shared(branches(sharedPlan)[0])).toBe(true)
  })
  it('循环引用去重，历史和默认打开方式不计入影响', () => {
    const plan = {
      ...sharedPlan,
      links: [reference('B'), reference('B', 'direct'), reference('C', 'history'), reference('C', 'opener')],
    }
    const rows = impacts(plan, new Set(['A']))
    expect(rows.length).toBe(1)
    expect(rows[0].rows.length).toBe(1)
  })
})
describe('迁移选择', () => {
  it('同名保留，较新的游戏进度只能另存', () => {
    const target = { state: 'conflict', newer: true } as Destination
    expect(canWrite(target, 'keep', '游戏存档')).toBe(false)
    expect(canWrite(target, 'copy', '游戏存档')).toBe(true)
    expect(canWrite(target, 'replace', '游戏存档')).toBe(false)
    expect(canWrite(target, 'replace', '应用配置')).toBe(true)
    expect(canWrite({ ...target, state: 'protected' }, 'replace')).toBe(false)
    const selected = new Set(['hidden'])
    const more = toggleSet(selected, ['A', 'B'])
    expect([...toggleSet(more, ['A', 'B'])]).toEqual(['hidden'])
    expect([...selected]).toEqual(['hidden'])
  })
  it('软件清单复制隐藏自选个人文件并阻止公式单元格', () => {
    const view = {
      matches: [],
      pack: {
        apps: [
          { kind: 'manual', name: 'private' },
          { id: 'a', kind: 'desktop', name: '=target', version: '1', arch: 'x64', publisher: 'vendor' },
        ],
      },
    } as unknown as Review
    expect(listText(view)).not.toContain('private')
    expect(listText(view)).toContain("'=target")
  })
})
