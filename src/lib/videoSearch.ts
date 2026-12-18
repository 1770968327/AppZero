import { create } from 'zustand'
import { call, win } from './api'
import { fail, toast } from './state'
import type { Scope } from '@/pages/video/model'

export type SearchProgress = {
  id: string
  state: 'running' | 'pausing' | 'paused' | 'stopping' | 'complete' | 'stopped' | 'failed'
  mode: Scope
  method: string
  folder: string
  examined: number
  found: number
  bytes: number
  updated: number
  revision: number
  fallback: boolean
  error: string
}

type SearchState = {
  task?: SearchProgress
  active: boolean
  open: boolean
  sending: boolean
}

export const useVideoSearch = create<SearchState>(() => ({ active: false, open: false, sending: false }))
const { getState: current, setState: set } = useVideoSearch
let generation = 0
let timer: number | undefined
let failures = 0

export const showSearch = () => set({ open: true })
export const minimizeSearch = () => set({ open: false })
const ongoing = (p: SearchProgress) => ['running', 'pausing', 'paused', 'stopping'].includes(p.state)
const read = () => call<SearchProgress>({ op: 'videoScanStatus' })

function accept(task: SearchProgress) {
  const prev = current().task
  const active = ongoing(task)
  const refresh = !active || task.revision !== (prev?.revision || 0)
  set({ task, active, sending: false, ...(!active && { open: false }) })
  if (refresh) window.dispatchEvent(new Event('video-batch'))
  if (active) {
    timer = window.setTimeout(poll, task.state === 'paused' ? 900 : 300)
    return
  }
  if (task.state === 'failed') fail(task.error || '查找视频未完成，请检查已保存的列表')
  else if (task.state === 'stopped')
    toast('已停止查找，保留了 ' + task.found.toLocaleString() + ' 个视频，可继续扫描')
  else if (task.mode === 'incremental')
    toast(
      '增量扫描完成，新增或变化 ' +
        task.updated.toLocaleString() +
        ' 个视频' +
        (task.fallback ? '，已补扫相关目录' : ''),
    )
  else
    toast(
      '找到 ' +
        task.found.toLocaleString() +
        ' 个视频，本次新增或变化 ' +
        task.updated.toLocaleString() +
        ' 个',
    )
  timer = window.setTimeout(() => set({ task: undefined }), 2050)
}

async function poll() {
  const epoch = ++generation
  try {
    const task = await read()
    if (epoch !== generation) return
    failures = 0
    if (task.id) accept(task)
    else set({ task: undefined, active: false, open: false, sending: false })
  } catch (e) {
    if (epoch !== generation) return
    if (++failures === 2) fail(e)
    timer = window.setTimeout(poll, 1100)
  }
}

// The native scan outlives Videos.tsx. Reattach even after the webview was reloaded.
export function attachVideoSearch() {
  const epoch = ++generation
  if (win)
    void read()
      .then((task) => {
        if (epoch === generation && ongoing(task)) accept(task)
      })
      .catch(fail)
  return () => {
    generation++
    window.clearTimeout(timer)
  }
}

export async function startSearch(mode: Scope) {
  if (current().active) return showSearch()
  const epoch = ++generation
  window.clearTimeout(timer)
  set({ active: true, open: true, sending: true, task: undefined })
  try {
    const task = await call<SearchProgress>({ op: 'videoScanStart', mode })
    if (epoch === generation) accept(task)
  } catch (e) {
    set({ active: false, open: false, sending: false })
    fail(e)
    // Another active search can be adopted, but an old completion must not
    // overwrite an error from an unsuccessful start.
    const task = await read().catch(() => undefined)
    if (epoch === generation && task && ongoing(task)) accept(task)
  }
}

export async function controlSearch(mode: 'pause' | 'resume' | 'stop') {
  const { task, active, sending } = current()
  if (!task || !active || sending) return
  const epoch = ++generation
  window.clearTimeout(timer)
  set({ sending: true })
  try {
    const reply = await call<SearchProgress>({ op: 'videoScanControl', id: task.id, mode })
    if (epoch === generation) accept(reply)
  } catch (e) {
    set({ sending: false })
    fail(e)
    if (epoch === generation) void poll()
  }
}

export async function stopSearchForExit() {
  if (current().sending) {
    toast('正在更新查找任务，请稍后再试')
    return false
  }
  await controlSearch('stop')
  for (let n = 0; n < 100 && current().active; n++) {
    if (current().task?.state !== 'stopping') return false
    await new Promise((resolve) => window.setTimeout(resolve, 100))
  }
  if (current().active) toast('仍在保存视频列表，请稍后再退出')
  return !current().active && current().task?.state !== 'failed'
}
