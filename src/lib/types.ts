export type Kind = 'desktop' | 'store' | 'portable' | 'orphan'
export type Page =
  | 'library'
  | 'discover'
  | 'mods'
  | 'videos'
  | 'space'
  | 'monitor'
  | 'startup'
  | 'vault'
  | 'history'
  | 'settings'
  | 'transfer'
export type Mode = 'normal' | 'force' | 'entry' | 'analyse' | 'cache' | 'reset' | 'orphan' | 'remains'
export type Tab = 'all' | 'desktop' | 'store' | 'portable' | 'recent' | 'protected'
export interface AppInfo {
  id: string
  name: string
  publisher: string
  version: string
  location: string
  registry: string
  command: string
  icon: string
  kind: Kind
  package: string
  family: string
  bytes: number
  installed: string
  arch: string
  hidden: boolean
  system: boolean
  msi: boolean
  blocked: string
  issue: string
  changed: string
  changedAt: number
  traced: boolean
  invalid: boolean
  dateSource: string
}
export interface Item {
  id: string
  appId: string
  appName: string
  kind: string
  path: string
  reason: string
  blocked: string
  bytes: number
  logical: number
  files: number
  privateBytes: number
  cacheBytes: number
  accounted: number
  accountedCache: number
  accountedPrivate: number
  canCopy: boolean
  nested: boolean
  registry: boolean
  directory: boolean
  browsable: boolean
}
export interface ReferenceLink {
  item: string
  app: string
  name: string
  path: string
  relation: string
  source: string
  level: 'candidate' | 'direct' | 'opener' | 'history' | 'registration' | 'component' | 'declaration'
}
export interface Plan {
  links: ReferenceLink[]
  id: string
  origin: string
  folders: Record<string, string[]>
  created: number
  mode: Mode
  apps: AppInfo[]
  related: AppInfo[]
  items: Item[]
  warnings: string[]
  commands: string[]
  skipped: number
}
export interface Disk {
  root: string
  free: number
  total: number
  external: boolean
}
export interface SystemInfo {
  version: string
  lab: boolean
  admin: boolean
  data: string
  disks: Disk[]
  profileRoot: string
}
export interface Registration {
  path: string
  fields: { name: string; key: string; display: string; bytes: number; kind: string }[]
}
export interface WindowTarget {
  pid: number
  name: string
  path: string
}
export interface Lookup {
  shortcut: string
  links: ReferenceLink[]
  warnings: string[]
  path: string
  directory: string
  matches: { id: string; name: string; reason: string; path: string; rank: number }[]
  portable: AppInfo | null
}
export interface Progress {
  stage: string
  detail: string
  done: number
  total: number
}
export interface Outcome {
  name: string
  ok: boolean
  message: string
  target: string
  record: string
  bytes: number
  denied: boolean
  ticket?: string
  locked?: boolean
  retry?: string
}
export interface Deferred {
  id: string
  created: number
  title: string
  targets: { location: string }[]
}
export interface ResultSet {
  title: string
  items: Outcome[]
  message?: string
  target?: Page
  remains?: string[]
  retry?: () => void
}
export interface ComponentEntry {
  id: string
  name: string
  category: string
  source: string
  scope: string
  command: string
  target: string
  enabled: boolean
  missing: boolean
  blocked: string
  publisher: string
  linked: string
  login: boolean
  status: string
  backup: string
}
export interface Backup {
  id: string
  batch: string
  app: string
  kind: string
  source: string
  time: number
  bytes: number
  files: number
  action: string
  status: string
  storage: string
}
export interface Finding {
  path: string
  reason: string
  group: string
}
export interface Discovery {
  programs: AppInfo[]
  orphans: AppInfo[]
  profiles: string[]
  clues: Finding[]
  scanned: number
  skipped: number
  roots: string[]
  limited: boolean
}
export interface Profile {
  id: string
  name: string
  path: string
  version: string
  game: string
  save: string
  saves: string[]
  mods: {
    id: string
    name: string
    kind: string
    index: number
    path: string
    present: boolean
    owners: string[]
  }[]
  error: string
  blocked: string
  warning: string
}
export interface Trace {
  proof?: { time: number; pid: number; image: string; kind: string; path: string }[]
  proofActive?: boolean
  proofPaused?: boolean
  proofTotal?: number
  trial?: boolean
  trialName?: string
  phase?: string
  decision?: string
  decidedAt?: number
  updates?: string[]
  interrupted?: boolean
  stale?: string[]
  segments: {
    phase?: string
    start: number
    end: number
    installer: string
    pid: number
    total: number
    exit: number | null
  }[]
  append: boolean
  id: string
  title: string
  start: number
  end: number
  roots: string[]
  warnings: string[]
  changes: { time: number; op: string; path: string; kind: string; app: string }[]
  total: number
  apps: AppInfo[]
  installer: string
  pid: number
  processes: string[]
  finished: boolean
  autoStop: boolean
  exit: number | null
  dropped: number
  primary: string
}
export interface JournalEntry {
  id: string
  time: number
  kind: string
  title: string
  detail: string
  target: string
  level: string
}
export interface RequestParams {
  op: string
  id?: string
  ids?: string[]
  mode?: string
  name?: string
  extra?: string
  path?: string
  paths?: string[]
  query?: string
  flag?: boolean
}
export type FontOption = 'round' | 'system' | { name: string; full: string }
export interface Typeface {
  name: string
  full: string
  han: boolean
  latin: boolean
}
export interface Settings {
  fontSize: number
  fontHan: FontOption
  fontLatin: FontOption
  typeface: 'round' | 'system' | 'custom'
  theme: 'light' | 'dark' | 'system'
  compact: boolean
  motion: boolean
  model: string
  ai: boolean
  recent: number
  themeAccent: 'iris' | 'blue' | 'lake'
}
