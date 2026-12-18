export type Purpose = 'local' | 'portable'
export type Conflict = 'keep' | 'copy' | 'replace'
export type Software = {
  omitted?: number
  failures?: string[]
  id: string
  name: string
  version: string
  publisher: string
  arch: string
  family: string
  kind: string
}
export type DataRow = {
  id: string
  owner: string
  kind: string
  relative: string
  source: string
  anchor: string
  size: number
  stamp: number
  hash: string
  caution?: string
  users: string[]
}
export type GameRef = {
  profile: string
  group: string
  index: number
  name: string
  source: string
  folder: boolean
  expected: number
  members: string[]
  blocked: string
}
export type Bundle = {
  incomplete?: boolean
  bindings: GameRef[]
  version: number
  id: string
  created: number
  apps: Software[]
  files: DataRow[]
  notes: string[]
  skipped: number
}
export type Receipt = {
  id: string
  path: string
  time: number
  apps: number
  files: number
  bytes: number
  local: boolean
  skipped: number
  kind: string
}
export type Written = { receipt: Receipt; failed: string[]; notes: string[] }
export type Destination = {
  direct: boolean
  newer: boolean
  prior_hash: string
  prior_size: number
  prior_stamp: number
  id: string
  path: string
  state: 'new' | 'same' | 'pending' | 'protected' | 'conflict'
  note: string
}
export type Match = { owner: string; name: string; installed: string; status: string; directory: string }
export type Review = {
  warning?: string
  id: string
  created: number
  path: string
  local: boolean
  pack: Bundle
  matches: Match[]
  targets: Destination[]
  maps: Record<string, string>
}
export const states = {
  new: '可恢复',
  same: '已一致',
  pending: '待匹配',
  protected: '保护中',
  conflict: '同名冲突',
}
export const canWrite = (target: Destination | undefined, policy: Conflict, kind = '') =>
  !target ||
  target.state === 'new' ||
  (target.state === 'conflict' &&
    policy !== 'keep' &&
    !(kind === '游戏存档' && policy === 'replace' && target.newer))
export function toggleSet(current: Set<string>, ids: string[], force?: boolean) {
  const on = force ?? !ids.every((id) => current.has(id))
  const next = new Set(current)
  for (const id of ids)
    if (on) next.add(id)
    else next.delete(id)
  return next
}
export const baseName = (path: string) => path.split(/[\\/]/).at(-1) ?? path
export const listText = (view: Review) => {
  const names = new Map(view.matches.map((m) => [m.owner, m.status]))
  const cell = (s: string) => s.replace(/[\t\n\r]/g, ' ').replace(/^\s*(?=[=+\-@])/, "'")
  return [
    ['软件', '旧版本', '架构', '发布者', '匹配结果', '未选项数', '未备份项数'],
    ...view.pack.apps
      .filter((a) => a.kind !== 'manual')
      .map((a) => [
        a.name,
        a.version,
        a.arch,
        a.publisher,
        names.get(a.id) ?? '',
        String(a.omitted ?? 0),
        String(a.failures?.length ?? 0),
      ]),
  ]
    .map((r) => r.map(cell).join('\t'))
    .join('\r\n')
}
