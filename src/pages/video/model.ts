import { bytes, dateTime } from '@/lib/utils'
export const sources: Record<string, string> = {
  wechat: '微信',
  qq: 'QQ',
  wecom: '企业微信',
  telegram: 'Telegram',
  discord: 'Discord',
  dingtalk: '钉钉',
  other: '其他社交',
}
export const kinds: Record<string, string> = {
  ...sources,
  local: '本地',
  unknown: '待识别',
  detect: '自动判断',
}
export const modes = { archive: '收纳', copy: '复制', move: '移动', rename: '重命名', trash: '移入回收站' }
export type Mode = keyof typeof modes
export type Clip = {
  id: string
  path: string
  name: string
  kind: string
  account: string
  evidence: string
  size: number
  modified: number
  duration: number
  width: number
  height: number
  format: string
  warning: string
  hash: string
  archived: string
  tags: string
  favorite: boolean
  duplicate: boolean
  similar: string
  hold: boolean
  eligible: boolean
}
export type Config = {
  sources: { path: string; kind: string; account: string }[]
  hidden: string[]
  destination: string
  privacy: boolean
  auto: boolean
  rules: {
    kinds: string[]
    minMb: number
    maxMb: number
    minSeconds: number
    minHeight: number
    names: string
    rename: boolean
    noMonth: boolean
  }
}
export type Step = { id: string; from: string; to: string; hash: string; size: number }
export type Issue = { path: string; reason: string }
export type Ticket = { id: string; time: number; mode: Mode; step: Step }
export type Proposal = { id: string; mode: Mode; entries: Step[]; skipped: Issue[]; bytes: number }
export type Result = {
  success: number
  skipped?: number
  issues?: Issue[]
  stopped?: boolean
  total?: number
  updated?: number
}
export type Data = {
  config: Config
  catalog: {
    items: Clip[]
    time: number
    examined: number
    skipped: number
    opaque: number
    updated: number
    scope: string
    roots: number
    resume?: { mode: Scope; examined: number; found: number } | null
    incremental?: boolean
  }
  receipts: Ticket[]
  encoder: string
  probe: boolean
  bundled: boolean
}
export type Panel =
  'scope' | 'rules' | 'settings' | 'transfer' | 'history' | 'space' | 'help' | 'tags' | 'rename'
export const duration = (n: number) =>
  n > 0
    ? [...(n >= 3600 ? [Math.floor(n / 3600)] : []), Math.floor((n % 3600) / 60), Math.floor(n % 60)]
        .map((s) => String(s).padStart(2, '0'))
        .join(':')
    : '—'
export function status(v: Clip) {
  if (v.warning) return '待检查'
  if (v.archived) return '已收纳'
  if (v.hold) return '暂不自动收纳'
  if (v.kind === 'local') return '原位置'
  if (v.kind === 'unknown') return '待确认'
  return v.eligible ? '可收纳' : '规则外'
}
export function info(v: Clip) {
  return [
    kinds[v.kind],
    v.account,
    duration(v.duration),
    bytes(v.size),
    v.width ? v.width + ' × ' + v.height : '',
    dateTime(v.modified),
  ]
    .filter(Boolean)
    .join(' · ')
}
export const scopes = {
  quick: '智能扫描',
  incremental: '增量扫描',
  custom: '指定目录',
  deep: '全盘扫描',
  resume: '继续上次扫描',
}
export type Scope = keyof typeof scopes
export const filters = {
  none: '全部状态',
  large: '大于 500 MB',
  favorite: '我的收藏',
  duplicate: '内容重复',
  similar: '画面相似',
  broken: '待检查',
  archived: '已收纳',
  ready: '可收纳',
}
export type Filter = keyof typeof filters
export function matchFilter(v: Clip, f: Filter) {
  switch (f) {
    case 'large':
      return v.size > 500 * 1024 * 1024
    case 'favorite':
      return v.favorite
    case 'duplicate':
      return v.duplicate
    case 'similar':
      return !!v.similar
    case 'broken':
      return !!v.warning
    case 'archived':
      return !!v.archived
    case 'ready':
      return status(v) === '可收纳'
    default:
      return true
  }
}
