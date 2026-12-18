import { itemLabels, leaf } from './utils'
import type { Plan, Lookup, ReferenceLink } from './types'
export type Branch = {
  key: string
  name: string
  path: string
  type: string
  reason: string
  guard: string
  size: number
  links: ReferenceLink[]
  owner: string
  appName: string
}
export const titles: Record<string, string> = {
  service: '系统服务',
  driver: '驱动程序',
  com: 'COM 组件',
  association: '打开方式',
  appPath: '启动路径',
}
export function referenceTitle(r: ReferenceLink) {
  return titles[r.relation] || r.relation
}
export function branches(p: Plan): Branch[] {
  const groups = new Map<string, ReferenceLink[]>()
  for (const l of p.links || []) {
    const existing = groups.get(l.item)
    if (existing) existing.push(l)
    else groups.set(l.item, [l])
  }
  const rows: Branch[] = p.items.map((i) => ({
    key: i.id,
    name: leaf(i.path),
    path: i.path,
    type: itemLabels[i.kind] || titles[i.kind] || i.kind,
    reason: i.reason,
    guard: i.blocked,
    size: i.accounted,
    links: groups.get(i.id) || [],
    owner: i.appId,
    appName: i.appName,
  }))
  for (const [n, l] of (groups.get('') || []).entries())
    rows.push({
      key: 'declared-' + n,
      name: l.name,
      path: l.path,
      type: l.relation,
      reason: l.source,
      guard: '声明仅供核对',
      size: 0,
      links: [l],
      owner: l.app,
      appName: p.apps.find((a) => a.id === l.app)?.name || '',
    })
  return rows.sort((a, b) => Number(!!b.links.length) - Number(!!a.links.length))
}
export function lookupRows(hit: Lookup): Branch[] {
  return (hit.links || []).map((l, n) => ({
    key: 'r' + n,
    name: l.name,
    path: l.path,
    type: referenceTitle(l),
    reason: l.source,
    guard: '',
    size: 0,
    owner: l.app,
    appName: l.name,
    links: [l],
  }))
}
const headings: Record<string, string> = {
  安装目录: '程序文件',
  安装位置: '程序文件',
  主程序: '程序文件',
  图标或主程序: '程序文件',
  卸载命令: '程序文件',
  快捷方式: '程序文件',
  启动项: '后台组件',
  系统服务: '后台组件',
  关联服务: '后台组件',
  关联驱动: '后台组件',
  驱动程序: '后台组件',
  计划任务: '后台组件',
  启动路径: '后台组件',
  游戏存档: '个人资料',
  个人数据: '个人资料',
  应用数据: '个人资料',
  'COM 组件': '插件与依赖',
  'ME3 引用': '插件与依赖',
  'ME3 配置': '插件与依赖',
  跟踪记录: '记录与线索',
  待核对: '记录与线索',
  旧安装位置: '记录与线索',
}
export const groupFor = (r: Branch) =>
  headings[r.type] || (/依赖|运行库|插件/.test(r.type) ? '插件与依赖' : '配置与登记')
export const shared = (r: Branch) =>
  r.links.some(
    (l) => !['history', 'opener', 'declaration'].includes(l.level) && (!l.app || l.app !== r.owner),
  )
export function relatedRows(rows: Branch[], chosen: Set<string>) {
  return rows.filter(
    (row) =>
      chosen.has(row.owner) ||
      row.links.some(
        (l) =>
          chosen.has(l.app) && l.level === 'candidate' && l.path.toLowerCase() === row.path.toLowerCase(),
      ),
  )
}
export function impacts(p: Plan, chosen: Set<string>, selected?: Set<string>, rows?: Branch[]) {
  const groups = new Map<
    string,
    { name: string; kind: string; rows: Branch[]; app: string; reason: string }
  >()
  const affected = relatedRows(rows || branches(p), chosen)
  for (const row of affected) {
    if (selected && !selected.has(row.key)) continue
    const links = row.links.filter((l) => !['opener', 'history', 'declaration'].includes(l.level))
    for (const ref of links) {
      if (ref.app && chosen.has(ref.app) && !chosen.has(row.owner) && ref.level === 'candidate') continue
      if (
        ref.level === 'registration' &&
        ref.app === row.owner &&
        !['service', 'driver', 'association', 'com'].includes(ref.relation)
      )
        continue
      const system = ref.level === 'registration' && ref.app === row.owner
      const key = system ? ref.source : ref.app || ref.name + '|' + ref.source
      const inside = !!ref.app && chosen.has(ref.app)
      const kind = system
        ? '系统关联'
        : inside
          ? '批次内共用'
          : ref.level === 'candidate'
            ? '可能关联'
            : '仍有引用'
      const name = system ? referenceTitle(ref) + ' · ' + leaf(ref.source) : ref.name
      const reason = system
        ? '移除程序可能使登记的组件或打开方式失效。请由原厂处理。'
        : inside
          ? '同批处理也要保留共用资源，先复查剩余使用者。'
          : ref.relation.startsWith('ME3')
            ? '删除源文件可能导致该配置无法加载。可在配置副本中停用。'
            : ref.level === 'component'
              ? '更改位置后可能无法启动。请先核对启动命令。'
              : '移除该位置可能影响启动、更新或读取配置。保留并核对引用。'
      const entry = groups.get(key) || { name, kind, app: system ? '' : ref.app, rows: [], reason }
      if (!entry.rows.includes(row)) entry.rows.push(row)
      groups.set(key, entry)
    }
    if (row.owner && !chosen.has(row.owner)) {
      const entry = groups.get(row.owner) || {
        name: row.appName,
        kind: '仍有引用',
        app: row.owner,
        rows: [],
        reason: '该软件共享安装位置，需保留共用项。',
      }
      if (!entry.rows.includes(row)) entry.rows.push(row)
      groups.set(row.owner, entry)
    }
  }
  return [...groups.values()].sort(
    (a, b) => Number(a.kind === '批次内共用') - Number(b.kind === '批次内共用'),
  )
}
