import { clsx, type ClassValue } from 'clsx'
import { twMerge } from 'tailwind-merge'
import type { AppInfo, Tab, Item, Plan } from './types'
export const cn = (...args: ClassValue[]) => twMerge(clsx(args))
export function bytes(input: number, zero = '0 B') {
  if (!Number.isFinite(input) || input <= 0) return zero
  const i = Math.min(Math.floor(Math.log(input) / Math.log(1024)), 4)
  const x = input / 1024 ** i
  return `${Number(x.toFixed(i === 0 ? 0 : x >= 100 ? 0 : x >= 10 ? 1 : 2))} ${['B', 'KB', 'MB', 'GB', 'TB'][i]}`
}
export const sum = <T>(list: T[], by: (v: T) => number) => list.reduce((acc, v) => acc + by(v), 0)
export function dateTime(n: number, seconds = false) {
  if (!n) return '—'
  const d = new Date(n)
  const fmt = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${fmt(d.getMonth() + 1)}-${fmt(d.getDate())} ${fmt(d.getHours())}:${fmt(d.getMinutes())}${seconds ? ':' + fmt(d.getSeconds()) : ''}`
}
export function duration(ms: number) {
  const total = Math.max(0, Math.floor(ms / 1000))
  const n = (t: number) => String(t).padStart(2, '0')
  return `${n(Math.floor(total / 3600))}:${n(Math.floor(total / 60) % 60)}:${n(total % 60)}`
}
export const leaf = (p: string) =>
  p
    .replace(/[\\/]+$/, '')
    .split(/[\\/]/)
    .pop() || p
export function searchTerms(query: string) {
  const text = query.trim()
  return text ? text.toLowerCase().split(/\s+/) : []
}
function containsTerms(q: string | string[], text: string) {
  const terms = typeof q === 'string' ? searchTerms(q) : q
  for (const term of terms) if (!text.includes(term)) return false
  return true
}
export function matches(q: string | string[], ...fields: string[]) {
  return !q.length || containsTerms(q, fields.join(' ').toLowerCase())
}
export const kindText = { desktop: '桌面程序', store: '商店应用', portable: '绿色软件', orphan: '孤立缓存' }
export const grouped = (a: AppInfo) => a.system || a.hidden
export const locked = (a: AppInfo) => !!a.blocked || grouped(a)
export function recent(a: AppInfo, days = 7) {
  const within = (when: number) => when > 0 && Date.now() >= when && Date.now() - when < days * 86400000
  return (
    (!!a.changed && within(a.changedAt)) ||
    (a.dateSource !== 'registry' && !!a.installed && within(new Date(a.installed + 'T00:00:00').valueOf()))
  )
}
// Inventory updates replace rows, including when a stable ID is reused.
// Normalize searchable fields once per row, only when a search needs them.
const searchText = new WeakMap<AppInfo, string>()
export function visible(a: AppInfo, tab: Tab, q: string | string[], days = 7) {
  if (!!grouped(a) !== (tab === 'protected')) return false
  if (tab === 'recent' && !recent(a, days)) return false
  if (tab !== 'all' && tab !== 'protected' && tab !== 'recent' && a.kind !== tab) return false
  if (!q.length) return true
  let text = searchText.get(a)
  if (text === undefined) {
    text = [a.name, a.publisher, a.version, a.location, a.family, a.package].join(' ').toLowerCase()
    searchText.set(a, text)
  }
  return containsTerms(q, text)
}
export const itemLabels: Record<string, string> = {
  install: '安装目录',
  appPath: '启动路径',
  association: '文件关联',
  com: 'COM 组件',
  service: '关联服务',
  driver: '关联驱动',
  cache: '缓存与日志',
  entry: '卸载登记',
  data: '应用数据',
  private: '个人数据',
  registry: '注册表',
  setting: '软件设置',
  link: '快捷方式',
  hint: '待核对',
  portable: '主程序',
  startup: '启动项',
  save: '游戏存档',
  trace: '跟踪记录',
}
// Keep the edge separator so "Orbit" and "Orbit Studio" are distinct.
const selectionKey = (i: Item) =>
  (i.registry ? 'R:' : 'F:') + i.path.replaceAll('/', '\\').toLowerCase().replace(/\\+$/, '') + '\\'
const sharesBranch = (a: string, b: string) => a.startsWith(b) || b.startsWith(a)
export const overlap = (a: Item, b: Item) => sharesBranch(selectionKey(a), selectionKey(b))
export function toggleItem(selected: string[], item: Item, p: Plan) {
  if (selected.includes(item.id)) return selected.filter((id) => id !== item.id)
  const chosen = new Set(selected)
  const key = selectionKey(item)
  const rest = p.items.filter((i) => chosen.has(i.id) && !sharesBranch(selectionKey(i), key))
  return [...rest.map((i) => i.id), item.id]
}
// Same as clicking the visible rows in sequence: every later click cancels
// earlier ancestors and descendants, even if that click is itself superseded.
export function selectMainItems(items: Item[]) {
  const later = new Set<string>()
  const parents = new Set<string>()
  const chosen: string[] = []
  for (let n = items.length - 1; n >= 0; n--) {
    const item = items[n],
      key = selectionKey(item)
    let cancelled = parents.has(key) || later.has(key)
    for (let i = key.indexOf('\\'); i >= 0 && i < key.length - 1; i = key.indexOf('\\', i + 1)) {
      const prefix = key.slice(0, i + 1)
      if (later.has(prefix)) cancelled = true
      parents.add(prefix)
    }
    if (!cancelled) chosen.push(item.id)
    later.add(key)
  }
  return chosen.reverse()
}
export function cleanText(e: unknown) {
  return String(e)
    .replace(/^Error: /, '')
    .slice(0, 600)
}
export function initials(s: string) {
  const parts = s
    .replace(/[()（）]/g, ' ')
    .split(/[\s\-_.]+/)
    .filter(Boolean)
  if (/[\u3400-\u9fff]/.test(parts[0] || '')) return parts[0][0]
  return ((parts[0] || '?')[0] + (parts[1]?.[0] || parts[0]?.[1] || '')).toUpperCase()
}
