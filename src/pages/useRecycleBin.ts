import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { call } from '@/lib/api'
import { get, runTask, toast } from '@/lib/state'
import { cleanText, matches, searchTerms } from '@/lib/utils'

export interface RecycledItem {
  id: string
  name: string
  from: string
  deleted: number
  bytes: number | null
  folder: boolean
  blocked: boolean
}
interface Listing {
  items: RecycledItem[]
  skipped: number
}
export type BinMode = 'restore' | 'delete'
export interface BinReport {
  succeeded: string[]
  issues: { id: string; message: string }[]
  stopped: boolean
  interruption?: string
}
export const original = (item: RecycledItem) => item.from.replace(/\\$/, '') + '\\' + item.name
export const columns = { name: '文件名称', from: '原位置', bytes: '大小', deleted: '删除时间' }
type Sort = keyof typeof columns
const byName = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })
// Native requests are capped independently. Never fetch more targets after the user confirms.
export const batchSize = 500
export function applyBin(list: RecycledItem[], mode: BinMode) {
  const ids = list.map((item) => item.id)
  const total = ids.length
  const batches = Math.ceil(total / batchSize)
  const stage = mode === 'delete' ? '正在永久删除' : '正在恢复到原位置'
  return runTask(stage, async (token, progress, stopping) => {
    const result: BinReport = { succeeded: [], issues: [], stopped: false }
    for (let start = 0; start < total; start += batchSize) {
      if (stopping()) {
        result.stopped = true
        break
      }
      const batch = ids.slice(start, start + batchSize)
      const prefix = batches > 1 ? `第 ${start / batchSize + 1} / ${batches} 批 · ` : ''
      progress({ stage, detail: prefix + '正在核对回收站项目', done: start, total })
      let active = true
      try {
        const part = await call<BinReport>(
          { op: 'recycleApply', mode, flag: mode === 'delete', ids: batch },
          (p) => {
            if (active) progress({ stage, detail: prefix + p.detail, done: start + p.done, total })
          },
          token,
        )
        result.succeeded.push(...part.succeeded)
        result.issues.push(...part.issues)
        if (part.stopped) {
          result.stopped = true
          break
        }
      } catch (e) {
        // A transport failure can leave the current batch's outcome unknown. Never replay it.
        result.stopped = true
        if (!stopping()) result.interruption = prefix + cleanText(e)
        break
      } finally {
        active = false
      }
    }
    return result
  })
}

export function useRecycleBin() {
  const [snapshot, setSnapshot] = useState<Listing>()
  const [error, setError] = useState('')
  const [refreshing, setRefreshing] = useState(false)
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState<'all' | 'file' | 'folder'>('all')
  const [sort, setSort] = useState<{ key: Sort; desc: boolean }>({ key: 'deleted', desc: true })
  const [batch, setBatch] = useState(false)
  const [chosen, choose] = useState(new Set<string>())
  const anchor = useRef('')
  const serial = useRef(0)
  const reading = useRef(false)
  const mounted = useRef(false)
  const reload = useCallback(async (reason: 'start' | 'auto' | 'manual' | 'write' = 'manual') => {
    if (!mounted.current || (reading.current && reason !== 'write')) return
    if (
      reason === 'auto' &&
      (document.hidden ||
        !document.hasFocus() ||
        get().busy ||
        get().confirm ||
        document.querySelector('[role=dialog]'))
    )
      return
    const ticket = ++serial.current
    reading.current = true
    if (reason !== 'auto') setRefreshing(true)
    try {
      const list = await call<Listing>({ op: 'recycleList' })
      if (ticket !== serial.current) return
      setSnapshot(list)
      setError('')
      const ids = new Set(list.items.filter((row) => !row.blocked).map((row) => row.id))
      choose((prev) => new Set([...prev].filter((id) => ids.has(id))))
      if (reason === 'manual') toast('已同步 Windows 回收站')
    } catch (e) {
      if (ticket === serial.current) setError(cleanText(e))
    } finally {
      if (ticket === serial.current) {
        reading.current = false
        setRefreshing(false)
      }
    }
  }, [])
  useEffect(() => {
    mounted.current = true
    void reload('start')
    const sync = () => void reload('auto')
    const timer = window.setInterval(sync, 10000)
    window.addEventListener('focus', sync)
    document.addEventListener('visibilitychange', sync)
    return () => {
      serial.current++
      reading.current = false
      mounted.current = false
      window.clearInterval(timer)
      window.removeEventListener('focus', sync)
      document.removeEventListener('visibilitychange', sync)
    }
  }, [reload])
  const sorted = useMemo(() => {
    const list = snapshot?.items.slice() ?? []
    const { key, desc } = sort
    return list.sort((a, b) => {
      const result =
        key === 'name' || key === 'from' ? byName.compare(a[key], b[key]) : (a[key] ?? -1) - (b[key] ?? -1)
      return (desc ? -result : result) || byName.compare(a.name, b.name) || a.id.localeCompare(b.id)
    })
  }, [snapshot, sort])
  const all = useMemo(() => sorted.filter((row) => !row.blocked), [sorted])
  const rows = useMemo(() => {
    const terms = searchTerms(query)
    if (!terms.length && filter === 'all') return sorted
    return sorted.filter(
      (item) =>
        (filter === 'all' || (filter === 'folder') === item.folder) && matches(terms, item.name, item.from),
    )
  }, [sorted, filter, query])
  const selected = useMemo(
    () => (chosen.size ? rows.filter((r) => chosen.has(r.id) && !r.blocked) : []),
    [rows, chosen],
  )
  const available = useMemo(
    () => (rows === sorted ? all : rows.filter((r) => !r.blocked)),
    [all, rows, sorted],
  )
  const clear = () => {
    choose(new Set())
    anchor.current = ''
  }
  const toggleBatch = () => {
    clear()
    setBatch(!batch)
  }
  const selectAll = () => {
    if (!available.length || error) return
    setBatch(true)
    anchor.current = ''
    if (selected.length === available.length) {
      clear()
      return
    }
    choose(new Set(available.map((r) => r.id)))
  }
  const toggle = (row: RecycledItem, index: number, shift: boolean) => {
    if (row.blocked || error) return
    setBatch(true)
    const last = shift ? rows.findIndex((r) => r.id === anchor.current) : -1
    const range = last < 0 ? [row] : rows.slice(Math.min(index, last), Math.max(index, last) + 1)
    const adding = !chosen.has(row.id)
    const next = new Set(chosen)
    for (const item of range) {
      if (item.blocked) continue
      if (adding) next.add(item.id)
      else next.delete(item.id)
    }
    choose(next)
    anchor.current = row.id
  }
  const afterWrite = (report?: BinReport) => {
    if (!mounted.current) return
    if (report) {
      const done = new Set(report.succeeded)
      setSnapshot((prev) => prev && { ...prev, items: prev.items.filter((r) => !done.has(r.id)) })
      choose((prev) => new Set([...prev].filter((id) => !done.has(id))))
      anchor.current = ''
    }
    void reload('write')
  }
  return {
    rows,
    all,
    excluded: (snapshot?.skipped ?? 0) + sorted.length - all.length,
    selected,
    chosen,
    available,
    sort,
    query,
    filter,
    batch,
    error,
    refreshing,
    pending: !snapshot && !error,
    skipped: snapshot?.skipped ?? 0,
    reload,
    clear,
    toggleBatch,
    toggle,
    selectAll,
    afterWrite,
    search: (s: string) => {
      setQuery(s)
      clear()
    },
    filterBy: (next: typeof filter) => {
      setFilter(next)
      clear()
    },
    order: (key: Sort) => {
      anchor.current = ''
      setSort({ key, desc: sort.key === key ? !sort.desc : key === 'bytes' || key === 'deleted' })
    },
  }
}
