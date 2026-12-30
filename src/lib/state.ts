import { create } from 'zustand'
import type { ReactNode } from 'react'
import { call, jobId, pick } from './api'
import type { Game } from './games'
import type {
  AppInfo,
  Discovery,
  Lookup,
  Mode,
  Outcome,
  Page,
  Plan,
  Profile,
  Progress,
  RequestParams,
  Registration,
  ResultSet,
  Settings,
  SystemInfo,
  Trace,
  WindowTarget,
} from './types'
import { cleanText, leaf } from './utils'

interface Confirm {
  title: string
  description: ReactNode
  ok: string
  danger?: boolean
  resolve: (v: boolean) => void
}
interface Busy extends Progress {
  token: string
  title: string
  cancelable: boolean
  canceling?: boolean
}
import { readSettings } from './preferences'

type State = {
  ruleSeed?: string
  familySeed?: string[]
  transferFile?: string
  transferSeed?: { ids: string[]; paths: string[]; move?: 'pick' | 'history' }
  page: Page
  info?: SystemInfo
  settings: Settings
  loading: boolean
  refreshing: boolean
  loadError: string
  revision: number
  apps: AppInfo[]
  images: Record<string, string>
  profileFiles: string[]
  profiles: Profile[]
  scan?: Discovery
  gameScan?: Discovery
  manageMods: false | 'all' | Game
  gameDrop?: string[]
  measured?: Plan
  activeTrace?: Trace
  traceOpen?: Trace
  selectedProfile?: string
  componentQuery: string
  registration?: Registration
  detail?: AppInfo
  lookup?: Lookup
  windows?: WindowTarget[]
  plan?: Plan
  results?: ResultSet
  busy?: Busy
  confirm?: Confirm
  toast?: { key: string; text: string; error: boolean }
  queueRunning: boolean
  dialogBusy: boolean
}
export const useAZ = create<State>(() => ({
  page: 'library',
  manageMods: false,
  settings: readSettings(),
  apps: [],
  images: {},
  loading: true,
  refreshing: false,
  loadError: '',
  revision: 0,
  componentQuery: '',
  profileFiles: [],
  profiles: [],
  queueRunning: false,
  dialogBusy: false,
}))
export const get = useAZ.getState
export const set = useAZ.setState
let windowRequest = 0
export function go(page: Page, componentQuery = '') {
  windowRequest++
  set({
    page,
    manageMods: false,
    gameDrop: undefined,
    componentQuery,
    familySeed: undefined,
    ruleSeed: undefined,
    registration: undefined,
    detail: undefined,
    windows: undefined,
    lookup: undefined,
    results: undefined,
    plan: undefined,
    traceOpen: undefined,
  })
}
export function beginMove(ids: string[] = [], history = false) {
  set({ transferSeed: { ids, paths: [], move: history ? 'history' : 'pick' } })
  go('transfer')
}
export function beginTransfer(ids: string[] = [], paths: string[] = []) {
  set({ transferSeed: { ids, paths } })
  go('transfer')
}
export function prefs(patch: Partial<Settings>) {
  const settings = { ...get().settings, ...patch }
  set({ settings })
  try {
    localStorage.setItem('appzero:preferences', JSON.stringify(settings))
  } catch {
    toast('本机存储不可用，设置仅在本次运行中生效', true)
  }
}
let dismiss = 0
export function toast(text: string, error = false) {
  window.clearTimeout(dismiss)
  set({ toast: { text, key: jobId(), error } })
  dismiss = window.setTimeout(() => set({ toast: undefined }), error ? 7800 : 3200)
}
export function fail(e: unknown) {
  const msg = cleanText(e)
  toast(msg, !msg.includes('已停止'))
}
export function ask(title: string, description: ReactNode, ok: string, danger = false): Promise<boolean> {
  if (get().confirm) return Promise.resolve(false)
  return new Promise((resolve) => set({ confirm: { title, description, ok, danger, resolve } }))
}
export function resolveAsk(v: boolean) {
  const c = get().confirm
  set({ confirm: undefined })
  c?.resolve(v)
}
export function bump() {
  set((s) => ({ revision: s.revision + 1 }))
}
export async function run<T>(title: string, input: RequestParams, cancelable = true): Promise<T | undefined> {
  return runTask(title, (token, progress) => call<T>(input, progress, token), cancelable)
}

// Keep one busy overlay and cancellation token across sequential native requests.
export async function runTask<T>(
  title: string,
  work: (
    token: ReturnType<typeof jobId>,
    progress: (p: Progress) => void,
    stopping: () => boolean,
  ) => Promise<T>,
  cancelable = true,
): Promise<T | undefined> {
  if (get().busy) return
  const token = jobId()
  set({ busy: { token, title, cancelable, stage: title, detail: '', done: 0, total: 0 } })
  try {
    return await work(
      token,
      (p) => {
        const current = get().busy
        if (current?.token === token) set({ busy: { ...current, ...p } })
      },
      () => get().busy?.token !== token || !!get().busy?.canceling,
    )
  } catch (e) {
    fail(e)
    return
  } finally {
    if (get().busy?.token === token) set({ busy: undefined })
  }
}
export async function safe<T>(input: RequestParams) {
  try {
    return await call<T>(input)
  } catch (e) {
    fail(e)
    return undefined
  }
}
export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast('已复制到剪贴板')
  } catch {
    toast('系统暂时无法访问剪贴板', true)
  }
}
export const reveal = (path: string, flag = false) => safe({ op: 'reveal', path, flag })
export function mergeApps(apps: AppInfo[]) {
  set((s) => {
    const byId = new Map(s.apps.map((a) => [a.id, a]))
    apps.forEach((a) => byId.set(a.id, a))
    return { apps: [...byId.values()] }
  })
}

export async function refresh(show = false) {
  if (get().refreshing) return
  set({ refreshing: true, loadError: '', measured: undefined })
  const errors: string[] = []
  const requests: Promise<void>[] = (['desktop', 'store'] as const).map(async (mode) => {
    try {
      const apps = await call<AppInfo[]>({ op: 'inventory', mode })
      set((s) => ({
        apps: [...s.apps.filter((a) => a.kind !== mode), ...apps],
        loading: mode === 'desktop' ? false : s.loading,
      }))
    } catch (e) {
      errors.push((mode === 'store' ? '商店应用' : '桌面程序') + ' · ' + cleanText(e))
    }
  })
  if (get().apps.some((a) => a.kind === 'portable'))
    requests.push(
      call<AppInfo[]>({ op: 'inventory', mode: 'portable' })
        .then((apps) => set((s) => ({ apps: [...s.apps.filter((a) => a.kind !== 'portable'), ...apps] })))
        .catch((e) => {
          errors.push('绿色软件 · ' + cleanText(e))
        }),
    )
  await Promise.all(requests)
  set({ refreshing: false, loading: false, loadError: errors.join(' / ') })
  bump()
  if (show && errors.length === 0) toast('已重新读取软件清单')
}
export function boot() {
  call<SystemInfo>({ op: 'info' })
    .then((info) => set({ info }))
    .catch(fail)
  return refresh()
}
export async function receiveLaunch(libraryFocus: (tab: 'store', query: string) => void) {
  const msg = await safe<{ kind: string; paths: string[] } | null>({ op: 'launchIntent' })
  if (!msg) return
  const s = get()
  if (s.busy || s.queueRunning || s.confirm || s.dialogBusy || document.querySelector('[role=dialog]')) {
    toast('当前操作尚未结束，未打开外部文件', true)
    return
  }
  if (msg.kind === 'vault') {
    go('vault')
    toast('可在待复查中重新检查上次被占用的文件')
    return
  }
  if (msg.kind === 'store') {
    libraryFocus('store', '')
  } else if (msg.kind === 'track') {
    go('monitor')
    if (s.activeTrace) {
      toast('已有跟踪正在运行。请先保存这次跟踪。')
      return
    }
    const path = msg.paths[0]
    if (
      !path ||
      !(await ask(
        '跟踪此安装包？',
        '来自外部的安装请求。核实来源后再启动。本次将实际运行 ' + path,
        '运行并跟踪',
      ))
    )
      return
    const activeTrace = await run<Trace>('建立安装前快照', { op: 'startMonitor', path }, false)
    if (activeTrace) set({ activeTrace })
  } else await inspectDrop(msg.paths)
}
export async function restorePoint() {
  if (
    !(await ask(
      '请求 Windows 创建还原点？',
      '需要管理员授权。此操作依赖 Windows 系统保护设置，系统可能复用近期的还原点。请另行备份重要文件。',
      '请求创建',
    ))
  )
    return
  const status = await run<string>('等待 Windows 系统保护', { op: 'restorePoint' }, false)
  if (status) {
    bump()
    toast(status)
  }
}
export async function plan(ids: string[], mode: Mode) {
  if (!ids.length) return
  const data = await run<Plan>(mode === 'remains' ? '复查卸载后的残留' : '正在生成预演', {
    op: 'plan',
    ids,
    mode,
  })
  if (data)
    set({
      plan: data,
      results: undefined,
      detail: undefined,
      windows: undefined,
      lookup: undefined,
      traceOpen: undefined,
    })
}
export async function report(
  mode: 'plan' | 'trace' | 'apps' | 'history',
  extra: string,
  id?: string,
  ids?: string[],
) {
  const result = await safe<string | null>({ op: 'export', mode, extra, id, ids })
  if (result) toast('已导出 ' + leaf(result))
}

// A fast scroll can mount hundreds of icons within a single batch interval.
// Only queue icons that still have a consumer when the request starts.
const needs = new Map<string, { count: number }>()
const fetchingIds = new Set<string>()
let fetching = false
export function wantIcon(id: string) {
  if (Object.hasOwn(get().images, id) || fetchingIds.has(id)) return
  const request = needs.get(id) ?? { count: 0 }
  if (!request.count) needs.set(id, request)
  request.count++
  if (!fetching) {
    fetching = true
    window.setTimeout(loadIcons, 35)
  }
  return () => {
    // A failed batch may already have been retried by a different row.
    if (--request.count === 0 && needs.get(id) === request) needs.delete(id)
  }
}
async function loadIcons() {
  const ids: string[] = []
  for (const id of needs.keys()) {
    needs.delete(id)
    fetchingIds.add(id)
    ids.push(id)
    if (ids.length === 20) break
  }
  if (!ids.length) {
    fetching = false
    return
  }
  try {
    const images = await call<Record<string, string>>({ op: 'icons', ids })
    set((s) => ({ images: { ...s.images, ...Object.fromEntries(ids.map((id) => [id, ''])), ...images } }))
  } catch {
    /* use monograms if an icon resource is unavailable */
  }
  fetchingIds.clear()
  if (needs.size) window.setTimeout(loadIcons, 30)
  else fetching = false
}
export async function showProfiles(paths: string[], focus = true) {
  const files = Array.from(new Set(paths))
  const profiles = await run<Profile[]>('分析 MOD 与存档引用', { op: 'profiles', paths: files }, false)
  if (profiles) {
    set({ profiles, profileFiles: profiles.map((p) => p.path), selectedProfile: profiles[0]?.id })
    if (focus) {
      go('mods')
      set({ manageMods: 'all' })
    }
    return true
  }
  return false
}
export async function inspectDrop(paths: string[]) {
  if (!paths.length || get().busy || get().queueRunning || get().confirm) return
  const packages = paths.filter((path) => /\.az(pack|local)$/i.test(path))
  if (packages.length) {
    if (paths.length !== 1) {
      toast('请一次只打开一份迁移包，其他文件可另行拖入。', true)
      return
    }
    if (get().dialogBusy || document.querySelector('[role=dialog]')) {
      toast('请先完成当前操作，再打开备份。', true)
      return
    }
    if (
      get().page === 'transfer' &&
      !(await ask(
        '切换到这份备份？',
        '将关闭本页当前预览和选择，已创建的文件会保留。打开前请核对来源。',
        '继续打开',
      ))
    )
      return
    set({ transferFile: packages[0] })
    go('transfer')
    return
  }
  const configs = paths.filter((p) => p.toLowerCase().endsWith('.me3'))
  if (configs.length) {
    await showProfiles([...configs, ...get().profileFiles])
    return
  }
  if (get().page === 'mods' && !get().manageMods) {
    set({ gameDrop: paths })
    return
  }
  if (paths.length > 1) {
    const data = await Promise.all(paths.slice(0, 30).map((path) => safe<Lookup>({ op: 'lookup', path })))
    const ids = new Set<string>()
    for (const result of data) {
      if (result?.portable) {
        mergeApps([result.portable])
        ids.add(result.portable.id)
      } else if (result?.matches.length === 1) ids.add(result.matches[0].id)
    }
    if (ids.size) await plan([...ids], 'analyse')
    toast(`已识别 ${ids.size} 款软件，多个匹配的文件请单独拖入`)
    return
  }
  const hit = await run<Lookup>('正在识别所属软件', { op: 'lookup', path: paths[0] }, false)
  if (!hit) return
  if (hit.portable) mergeApps([hit.portable])
  set({ windows: undefined, lookup: hit, detail: undefined })
}
export async function browse(type: 'folder' | 'any' | 'me3') {
  try {
    const path = await pick(type)
    if (path) await inspectDrop([path])
  } catch (e) {
    fail(e)
  }
}
export async function registration(id: string, extra?: string) {
  const data = await run<Registration>('只读检查注册表', { op: 'registryDetails', id, extra }, false)
  if (data) set({ registration: data })
}
export async function selectWindow() {
  const request = ++windowRequest
  const page = get().page
  // Enumerating other applications can take longer than opening a local
  // detail. An old answer must not replace the user's newer interaction.
  const current = () => {
    const s = get()
    return (
      request === windowRequest &&
      page === s.page &&
      !s.detail &&
      !s.plan &&
      !s.lookup &&
      !s.busy &&
      !s.confirm &&
      !s.registration &&
      !document.querySelector('[role=dialog],[role=alertdialog]')
    )
  }
  try {
    const windows = await call<WindowTarget[]>({ op: 'windows' })
    if (current()) set({ windows })
  } catch (error) {
    if (current()) fail(error)
  }
}
export function showOutcome(title: string, items: Outcome[], message?: string, target?: Page) {
  bump()
  set({ results: { title, items, message, target } })
}

export async function stopMonitor(exiting = false) {
  const trace = await run<Trace>('整理安装跟踪记录', { op: 'stopMonitor' }, false)
  if (trace) {
    go('monitor')
    set({ activeTrace: undefined, traceOpen: trace })
    if (!exiting) {
      refresh()
      toast(`跟踪结束，已记录 ${trace.total} 条变化`)
    }
  }
  return !!trace
}
export async function openTrace(id: string) {
  const trace = await safe<Trace>({ op: 'trace', id })
  if (trace) set({ traceOpen: trace })
}
