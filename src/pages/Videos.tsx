import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import { Tooltip } from 'radix-ui'
import {
  Archive,
  ArrowDown,
  ArrowUp,
  CheckSquare,
  Copy,
  Ellipsis,
  EyeOff,
  FileVideo2,
  FolderInput,
  FolderOpen,
  FolderSearch,
  FolderSync,
  HardDrive,
  History,
  Layers,
  Link2,
  ListFilter,
  Play,
  RefreshCw,
  ScanSearch,
  SearchX,
  Settings2,
  ShieldCheck,
  Star,
  Tag,
  Trash2,
  Undo2,
  X,
  Pencil,
  Files,
  ChartPie,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Header,
  Input,
  Loading,
  Menu,
  Modal,
  Note,
  SearchField,
  Tabs,
  VirtualList,
  type MenuItem,
} from '@/components/common'
import { call, pick } from '@/lib/api'
import { showSearch, startSearch, useVideoSearch } from '@/lib/videoSearch'
import { SearchBar } from '@/components/VideoSearch'
import { ask, bump, copyText, fail, get, reveal, run, safe, toast, useAZ } from '@/lib/state'
import { bytes, cn, dateTime, matches, searchTerms, sum } from '@/lib/utils'
import { libraryFocus } from './Library'
import {
  duration,
  filters,
  kinds,
  matchFilter,
  modes,
  scopes,
  sources,
  status,
  info,
  type Clip,
  type Data,
  type Filter,
  type Mode,
  type Panel,
  type Proposal,
  type Result,
  type Scope,
  type Ticket,
} from './video/model'
import Options from './video/Options'
import './video/videos.css'

const sections = [
  ['all', '全部视频'],
  ['local', '本地视频'],
  ['wechat', '微信'],
  ['qq', 'QQ'],
  ['social', '其他社交'],
  ['unknown', '待识别'],
] as const
type Section = (typeof sections)[number][0]
type SortKey = 'name' | 'kind' | 'duration' | 'size' | 'modified'
const compare = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })
const compactPath = (v: Clip) => {
  const folder = v.path.slice(0, -v.name.length).replace(/[\\/]$/, '')
  const parts = folder.split(/[\\/]/)
  if (v.account && sources[v.kind]) return v.account + '  ·  ' + parts.slice(-2).join('\\')
  return folder.length > 36 && parts.length > 3 ? parts[0] + '\\…\\' + parts.slice(-2).join('\\') : folder
}
const selectedIds = (list: Clip[]) => list.map((v) => v.id)
const previewCache = new Map<string, string>()
// Wait for one of the three decoder slots instead of polling per visible row.
// Full-size hovers and details get the next slot before the scrolling list.
const waiting = new Set<() => void>()
const previews = new Set<() => void>()
let requests = 0
function drainThumbs() {
  while (requests < 3) {
    const queue = previews.size ? previews : waiting
    const next = queue.values().next().value
    if (!next) return
    queue.delete(next)
    next()
  }
}
function Thumb({
  v,
  privateMode,
  large = false,
  encoder,
}: {
  v: Clip
  privateMode: boolean
  large?: boolean
  encoder: string
}) {
  const key = [large, v.id, v.modified, v.size, encoder].join(':')
  const [loaded, setLoaded] = useState<{ key: string; src: string }>()
  const allowed = !privateMode && !v.warning
  const img = allowed && (loaded?.key === key ? loaded.src : previewCache.get(key))
  useEffect(() => {
    if (!allowed) return
    const cached = previewCache.get(key)
    if (cached !== undefined) {
      setLoaded({ key, src: cached })
      return
    }
    let alive = true
    const queue = large ? previews : waiting
    const decode = () => {
      const recent = previewCache.get(key)
      if (recent !== undefined) {
        setLoaded({ key, src: recent })
        return
      }
      requests++
      call<string | null>({ op: 'videoThumb', id: v.id, flag: large })
        .then((s) => {
          if (!alive) return
          if (previewCache.size >= 110) previewCache.delete(previewCache.keys().next().value!)
          previewCache.set(key, s || '')
          setLoaded({ key, src: s || '' })
        })
        .catch(() => {})
        .finally(() => {
          requests--
          drainThumbs()
        })
    }
    const timer = window.setTimeout(
      () => {
        queue.add(decode)
        drainThumbs()
      },
      large ? 0 : 50,
    )
    return () => {
      alive = false
      queue.delete(decode)
      clearTimeout(timer)
    }
  }, [key, v.id, allowed, large])
  const mark = (
    <span className={cn('vm-thumb', large && 'big', 'v-' + v.kind)}>
      {privateMode ? <EyeOff /> : img ? <img alt="" decoding="async" src={img} /> : <FileVideo2 />}
      {!large && !privateMode && img && <Play className="vm-play" />}
    </span>
  )
  if (large || privateMode || !img) return mark
  return (
    <Tooltip.Root delayDuration={350}>
      <Tooltip.Trigger asChild>{mark}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content sideOffset={6} collisionPadding={12} className="vm-peek">
          <Thumb v={v} privateMode={false} large encoder={encoder} />
          <small>
            {v.name} · {duration(v.duration)}
          </small>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}

function VideoUsage({ items }: { items: Clip[] }) {
  const usage = new Map<string, { count: number; size: number }>()
  let total = 0
  for (const clip of items) {
    const row = usage.get(clip.kind) ?? { count: 0, size: 0 }
    row.count++
    row.size += clip.size
    total += clip.size
    usage.set(clip.kind, row)
  }
  if (!items.length) return <p>暂无可统计的视频</p>
  return (
    <div className="vm-usage">
      <div className="vm-line">
        <b>全部视频 · {items.length.toLocaleString('zh-CN')} 个</b>
        <strong>{bytes(total)}</strong>
      </div>
      {Array.from(usage, ([kind, row]) => (
        <div key={kind} className={'v-' + kind}>
          <div className="vm-line">
            <span>
              {kinds[kind]} · {row.count.toLocaleString('zh-CN')} 个
            </span>
            <span>{bytes(row.size)}</span>
          </div>
          <div className="vm-track" aria-hidden="true">
            <i style={{ width: (total ? (row.size / total) * 100 : 0) + '%' }} />
          </div>
        </div>
      ))}
    </div>
  )
}
// Render a bounded number of paths even for a drive-sized batch.
function Review({ plan }: { plan: Proposal }) {
  const [page, setPage] = useState(0)
  const count = plan.entries.length + plan.skipped.length
  const start = page * 100
  const firstSkipped = Math.max(0, start - plan.entries.length)
  const lastSkipped = Math.max(0, start + 100 - plan.entries.length)
  return (
    <>
      {count > 100 && (
        <div className="vm-line">
          <Button variant="outline" size="sm" disabled={!page} onClick={() => setPage(page - 1)}>
            上一页
          </Button>
          <span>
            {start + 1} – {Math.min(start + 100, count)} / {count}
          </span>
          <Button
            variant="outline"
            size="sm"
            disabled={start + 100 >= count}
            onClick={() => setPage(page + 1)}
          >
            下一页
          </Button>
        </div>
      )}
      <div className="vm-review">
        {plan.entries.slice(start, start + 100).map((s) => (
          <div key={s.id}>
            <bdi>{s.from}</bdi>
            <small>
              {s.to || 'Windows 回收站'} · {bytes(s.size)}
            </small>
          </div>
        ))}
        {plan.skipped.slice(firstSkipped, lastSkipped).map((s) => (
          <div key={s.path}>
            <bdi>{s.path}</bdi>
            <small className="warn-text">{s.reason}</small>
          </div>
        ))}
      </div>
    </>
  )
}

export default function Videos() {
  const scanning = useVideoSearch((s) => s.active)
  const [data, update] = useState<Data>()
  const [error, setError] = useState(false)
  const redirect = useAZ((s) => s.componentQuery)
  const [panel, open] = useState<Panel | undefined>(() =>
    (!scanning || redirect === 'space') && ['transfer', 'space', 'history'].includes(redirect)
      ? (redirect as Panel)
      : undefined,
  )
  const [detail, inspect] = useState<Clip>()
  const [plan, preview] = useState<Proposal>()
  const [summary, report] = useState<Result>()
  const [tab, change] = useState<Section>('all')
  const [q, search] = useState('')
  const [filter, show] = useState<Filter>('none')
  const [batch, multi] = useState(false)
  const [chosen, choose] = useState(new Set<string>())
  const [sort, order] = useState<{ by: SortKey; down: boolean }>({ by: 'modified', down: true })
  const [value, setValue] = useState('')
  const anchor = useRef(-1)
  const serial = useRef(0)
  const reload = async () => {
    const seq = ++serial.current
    try {
      const next = await call<Data>({ op: 'videoList' })
      if (seq === serial.current) {
        update(next)
        setError(false)
      }
    } catch (e) {
      if (seq === serial.current) {
        setError(true)
        fail(e)
      }
    }
  }
  const clear = () => {
    choose(new Set())
    anchor.current = -1
  }
  const exit = () => {
    clear()
    multi(false)
  }
  const reset = () => {
    exit()
    change('all')
    search('')
    show('none')
  }
  const replace = (v: Data) => {
    serial.current++
    if (v.config.privacy) previewCache.clear()
    update(v)
    setError(false)
  }
  const items = data?.catalog.items
  const ordered = useMemo(() => {
    const rows = (items || []).filter(
      (v) =>
        (tab === 'all' ||
          tab === v.kind ||
          (tab === 'social' && !!sources[v.kind] && !['qq', 'wechat'].includes(v.kind))) &&
        matchFilter(v, filter),
    )
    return rows.sort((a, b) => {
      if (filter === 'duplicate' || filter === 'similar') {
        const key = filter === 'duplicate' ? 'hash' : 'similar'
        const rank = a[key].localeCompare(b[key])
        if (rank) return rank
      }
      const { by, down } = sort
      const d = by === 'kind' || by === 'name' ? compare.compare(a[by], b[by]) : a[by] - b[by]
      return (down ? -d : d) || a.path.localeCompare(b.path)
    })
  }, [items, tab, filter, sort])
  const list = useMemo(() => {
    const terms = searchTerms(q)
    return terms.length
      ? ordered.filter((v) => matches(terms, v.path, v.account, v.tags, kinds[v.kind], v.format))
      : ordered
  }, [ordered, q])
  const selected = useMemo(() => (chosen.size ? list.filter((v) => chosen.has(v.id)) : []), [list, chosen])
  const total = useMemo(() => sum(list, (v) => v.size), [list])
  const table = useRef<HTMLDivElement>(null)
  const resetKey = [q, tab, sort.by, sort.down, filter].join('/')
  const previousRows = useRef({ list, resetKey })
  useLayoutEffect(() => {
    const old = previousRows.current
    previousRows.current = { list, resetKey }
    const el = table.current?.querySelector<HTMLElement>('.vlist')
    if (!el?.scrollTop || old.resetKey !== resetKey) return
    const height = el.querySelector<HTMLElement>('.app-row')?.parentElement?.offsetHeight
    if (!height) return
    const first = Math.floor(el.scrollTop / height)
    const to = list.findIndex((v) => v.id === old.list[first]?.id)
    if (to >= 0 && to !== first) el.scrollTop += (to - first) * height
  }, [list, resetKey])
  const selectAll = () => {
    multi(true)
    choose(new Set(selectedIds(list)))
    anchor.current = -1
  }
  const toggle = (i: number, shift: boolean) => {
    const next = new Set(chosen)
    const add = !next.has(list[i].id)
    const last = shift && anchor.current >= 0 ? anchor.current : i
    for (const v of list.slice(Math.min(i, last), Math.max(i, last) + 1))
      if (add) next.add(v.id)
      else next.delete(v.id)
    choose(next)
    anchor.current = i
    multi(true)
  }
  useEffect(() => {
    const sync = () => {
      void reload()
      clear()
    }
    sync()
    const onBatch = () => void reload()
    window.addEventListener('video-batch', onBatch)
    window.addEventListener('video-refreshed', sync)
    return () => {
      serial.current++
      window.removeEventListener('video-batch', onBatch)
      window.removeEventListener('video-refreshed', sync)
    }
  }, [])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (
        get().busy ||
        get().confirm ||
        document.querySelector('[role=dialog],[role=menu]') ||
        e.target instanceof HTMLInputElement ||
        get().page !== 'videos'
      )
        return
      if (e.key === 'Escape') exit()
      if (!scanning && e.ctrlKey && e.key.toLowerCase() === 'a' && list.length) {
        e.preventDefault()
        selectAll()
      }
      if (e.key === 'F5') {
        e.preventDefault()
        void scan(data?.catalog.resume ? 'resume' : data?.catalog.incremental ? 'incremental' : 'quick')
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  const scan = async (mode: Scope) => {
    if (scanning) return showSearch()
    if (mode === 'custom' && !data?.config.sources.length) {
      open('scope')
      toast('请先添加扫描目录')
      return
    }
    if (
      mode !== 'resume' &&
      data?.catalog.resume &&
      !(await ask('重新扫描？', '已收录的视频会保留，新任务将替换上次的扫描进度。', '重新扫描'))
    )
      return
    exit()
    await startSearch(mode)
  }
  const analyze = async (f: 'duplicate' | 'similar' | 'broken') => {
    const res = await run<Data>(
      f === 'duplicate' ? '核对视频内容' : f === 'similar' ? '比对画面和时长' : '检查视频轨道和完整性',
      { op: f === 'duplicate' ? 'videoHash' : f === 'similar' ? 'videoSimilar' : 'videoCheck' },
    )
    if (res) {
      replace(res)
      reset()
      show(f)
    }
  }
  const edit = async (list: Clip[], mode: 'favorite' | 'tags', flag = false) => {
    if (!list.length) return
    const res = await run<Data>(
      '更新视频标记',
      { op: 'videoEdit', ids: selectedIds(list), name: value, flag, mode },
      false,
    )
    if (res) {
      replace(res)
      open(undefined)
      inspect(undefined)
      toast('已更新 ' + list.length + ' 个视频')
    }
  }
  const updateTags = (v?: Clip) => {
    setValue(v?.tags || '')
    open('tags')
  }
  const prepare = async (mode: Mode, items: Clip[], name = '') => {
    if (mode === 'archive' && !data?.config.destination) {
      open('rules')
      toast('先选择收纳位置并保存规则')
      return
    }
    if (!items.length) {
      toast(
        mode === 'archive'
          ? '当前列表没有符合条件的社交视频，请检查收纳规则和已收纳状态'
          : '当前范围没有可处理的视频',
      )
      return
    }
    let path = ''
    if (mode === 'copy' || mode === 'move') {
      const result = await pick('folder').catch(fail)
      if (!result) return
      path = result
    }
    const result = await run<Proposal>('生成' + modes[mode] + '预览', {
      op: 'videoPlan',
      mode,
      path,
      ids: selectedIds(items),
      name,
    })
    if (result) {
      open(undefined)
      inspect(undefined)
      preview(result)
    }
  }
  const accept = async () => {
    if (!plan) return
    const risky = ['move', 'trash', 'rename'].includes(plan.mode)
    if (
      risky &&
      !(await ask(
        '确认' + modes[plan.mode] + '？',
        plan.mode === 'trash'
          ? '选中的 ' + plan.entries.length + ' 个文件将交给 Windows 回收站处理。请先确认有可用备份。'
          : '将改变 ' + plan.entries.length + ' 个本地文件的原位置或名称，现有引用可能失效。',
        '确认' + modes[plan.mode],
        true,
      ))
    )
      return
    const res = await run<Result>(modes[plan.mode] + '视频', { op: 'videoCommit', id: plan.id, flag: true })
    preview(undefined)
    exit()
    await reload()
    bump()
    if (res) {
      if (res.issues?.length || res.stopped) report(res)
      else
        toast(
          '已' +
            modes[plan.mode] +
            ' ' +
            res.success +
            ' 个视频' +
            (res.skipped ? '，按预览跳过 ' + res.skipped + ' 项' : ''),
        )
    }
  }
  const undo = async (t: Ticket) => {
    if (
      !(await ask(
        '撤回这次' + modes[t.mode] + '？',
        <>
          <p>
            {['archive', 'copy'].includes(t.mode)
              ? '原件和副本未变化时，将副本移入回收站。撤回的收纳项目暂停自动复制。'
              : '文件未变动且原位置空闲时，移回原位置。'}
          </p>
          <div className="confirm-list">{t.step.to}</div>
        </>,
        '确认撤回',
      ))
    )
      return
    if (await run<boolean>('核对视频并撤回', { op: 'videoUndo', id: t.id, flag: true })) {
      await reload()
      bump()
      toast('已撤回')
    }
  }
  const activate = (v: Clip, i: number, e: MouseEvent) => {
    if (!scanning && (batch || e.ctrlKey || e.shiftKey)) toggle(i, e.shiftKey)
    else inspect(v)
  }
  const close = () => open(undefined)
  if (error)
    return (
      <Empty title="没有读到视频索引" icon={RefreshCw}>
        <Button onClick={reload}>重新读取</Button>
      </Empty>
    )
  if (!data) return <Loading text="正在读取视频索引…" />
  const { catalog: cat, config: cfg } = data
  const columns: [SortKey, string][] = [
    ['name', '视频名称 / 位置'],
    ['kind', '来源'],
    ['duration', '时长'],
    ['size', '大小'],
    ['modified', '修改日期'],
  ]
  const toolbar: MenuItem[] = [
    { label: '查找重复视频', icon: Files, run: () => analyze('duplicate') },
    { label: '查找相似视频', icon: Layers, run: () => analyze('similar') },
    { label: '检查视频完整性', icon: ShieldCheck, run: () => analyze('broken') },
    '-',
    { label: '视频占用', icon: ChartPie, run: () => open('space') },
    { label: '整理记录与撤回', icon: History, run: () => open('history') },
    { label: '打开回收站', icon: Trash2, run: () => libraryFocus('recycle') },
    '-',
    { label: '收纳规则', icon: Settings2, run: () => open('rules') },
    { label: '隐私与组件', icon: EyeOff, run: () => open('settings') },
    { label: '备份与迁移', icon: FolderSync, run: () => open('transfer') },
  ]
  const actions: MenuItem[] = [
    { label: '复制到…', icon: Copy, run: () => prepare('copy', selected) },
    { label: '移动到…', icon: FolderInput, run: () => prepare('move', selected) },
    {
      label: '智能重命名',
      icon: Pencil,
      run: () => {
        setValue('')
        open('rename')
      },
    },
    { label: '设置标签', icon: Tag, run: () => updateTags() },
    { label: '批量收藏', icon: Star, run: () => edit(selected, 'favorite', true) },
    { label: '取消收藏', icon: Star, run: () => edit(selected, 'favorite', false) },
    '-',
    { label: '移入回收站', icon: Trash2, danger: true, run: () => prepare('trash', selected) },
  ]
  const play = (v: Clip) => safe({ op: 'videoPlay', id: v.id })
  const thumbProps = { privateMode: cfg.privacy, encoder: data.encoder }
  const analyzed = ['duplicate', 'similar', 'broken'].includes(filter)
  const filterHint =
    filter === 'duplicate'
      ? '按完整内容指纹分组，请核对后手动选择。'
      : filter === 'similar'
        ? '按封面与时长分组，仅供比较。没有可用封面时可启用 FFmpeg。'
        : filter === 'broken'
          ? data.encoder
            ? '包含解码失败或超时的视频。'
            : '已检查封装和轨道。可在隐私与组件中启用完整解码。'
          : ''
  const archive = () =>
    prepare(
      'archive',
      selected.length
        ? selected
        : list.filter((v) => cfg.rules.kinds.includes(v.kind) && !v.archived && !v.warning),
    )
  return (
    <>
      <Header
        title="视频管理"
        subtitle={
          <span className="ellipsis">
            {cat.time
              ? list.length.toLocaleString() +
                ' 个视频 · ' +
                bytes(total) +
                (cfg.auto ? '  ·  自动收纳已开启' : '')
              : '按来源整理视频，保留聊天原件'}
          </span>
        }
        actions={
          <>
            <SearchField
              hotkey
              value={q}
              onChange={(s) => {
                search(s)
                clear()
              }}
              placeholder="搜索视频、账号或标签"
              className="vm-search"
            />
            {scanning ? (
              <Button variant="outline" size="icon" aria-label="展开查找进度" onClick={showSearch}>
                <ScanSearch />
              </Button>
            ) : (
              <Menu
                items={(Object.keys(scopes) as Scope[])
                  .filter((k) => k !== 'resume' || cat.resume)
                  .map((k) => ({
                    label: scopes[k],
                    icon: {
                      quick: ScanSearch,
                      incremental: RefreshCw,
                      deep: HardDrive,
                      custom: FolderOpen,
                      resume: Play,
                    }[k],
                    hint:
                      k === 'incremental'
                        ? cat.incremental
                          ? 'F5'
                          : '需先完成扫描'
                        : k === 'resume'
                          ? 'F5'
                          : undefined,
                    disabled: k === 'incremental' && !cat.incremental,
                    run: () => scan(k),
                  }))}
              >
                <Button aria-label="扫描视频" variant="outline" size="icon">
                  <ScanSearch />
                </Button>
              </Menu>
            )}
            <Button onClick={archive} disabled={scanning || (batch && !selected.length)}>
              <Archive />
              {batch ? '收纳所选' : '收纳预览'}
            </Button>
          </>
        }
      />
      <div className="bar vm-bar">
        <Tabs<Section>
          options={sections}
          value={tab}
          change={(t) => {
            change(t)
            clear()
          }}
        />
        <div className="row vm-actions">
          <Menu
            items={(Object.keys(filters) as Filter[]).map((k) => ({
              label: filters[k],
              disabled: scanning && ['duplicate', 'similar', 'broken'].includes(k),
              run: () => {
                if (['duplicate', 'similar', 'broken'].includes(k))
                  void analyze(k as 'duplicate' | 'similar' | 'broken')
                else {
                  show(k)
                  clear()
                }
              },
            }))}
          >
            <Button size="icon-sm" variant={filter === 'none' ? 'ghost' : 'secondary'} aria-label="筛选视频">
              <ListFilter />
            </Button>
          </Menu>
          <Button
            size="sm"
            variant="outline"
            title="扫描范围和收纳规则"
            aria-label="扫描范围"
            disabled={scanning}
            onClick={() => open('scope')}
          >
            <FolderSearch />
            <span>扫描范围</span>
          </Button>
          <Button
            size="sm"
            variant={batch ? 'secondary' : 'outline'}
            aria-label={batch ? '退出多选' : '批量操作'}
            disabled={scanning}
            onClick={() => {
              if (batch) exit()
              else multi(true)
            }}
          >
            {batch ? <X /> : <CheckSquare />}
            <span>{batch ? '退出多选' : '批量操作'}</span>
          </Button>
          <Menu
            items={
              scanning
                ? toolbar.map((item) =>
                    item === '-' || ['视频占用', '打开回收站'].includes(item.label)
                      ? item
                      : { ...item, disabled: true },
                  )
                : toolbar
            }
          >
            <Button variant="ghost" size="icon-sm" aria-label="更多视频工具">
              <Ellipsis />
            </Button>
          </Menu>
        </div>
      </div>
      {filter !== 'none' && (
        <div className="vm-filter" key={filter}>
          <button
            className="inline-link"
            title="清除当前筛选"
            onClick={() => {
              show('none')
              clear()
            }}
          >
            {filters[filter]}
            <X size={13} />
          </button>
          {analyzed && (
            <span title={filterHint} className="ellipsis">
              {filterHint}
            </span>
          )}
        </div>
      )}

      <SearchBar resume={cat.resume} onResume={() => void scan('resume')} />
      <div ref={table} className={cn('data-table vm-table', batch && 'selecting')}>
        {cat.time > 0 && (
          <div className="vm-grid list-header">
            {columns.map(([id, title]) => (
              <div key={id} className={'column-label vm-' + id}>
                {id === 'name' && batch && (
                  <Checkbox
                    aria-label="选择全部匹配视频"
                    checked={!!selected.length && (selected.length === list.length || 'indeterminate')}
                    onCheckedChange={() => (selected.length === list.length ? clear() : selectAll())}
                  />
                )}
                <button
                  onClick={() => {
                    order({ by: id, down: sort.by === id ? !sort.down : id !== 'name' })
                    anchor.current = -1
                  }}
                  className={cn(sort.by === id && 'sorted')}
                >
                  {title}
                  {sort.by === id && (sort.down ? <ArrowDown /> : <ArrowUp />)}
                </button>
              </div>
            ))}
            <div>收纳状态</div>
            <div />
          </div>
        )}
        {scanning && !cat.items.length ? (
          <Empty
            icon={ScanSearch}
            title="正在查找本地视频"
            hint="找到的视频会分批出现在这里，切换页面也会继续查找。"
          />
        ) : !cat.time ? (
          <div className="vm-start">
            <div className="vm-art" aria-hidden="true">
              <i />
              <i />
              <i>
                <Play fill="currentColor" />
              </i>
            </div>
            <h2>把散落在各处的视频放到一起看</h2>
            <p>
              <span>从微信、QQ、下载和视频文件夹开始。</span>
              <span>扫描只建立列表，不移动原文件。</span>
            </p>
            <div className="row gap-2">
              <Button onClick={() => scan('quick')}>
                <ScanSearch />
                智能扫描
              </Button>
              <Button variant="outline" onClick={() => scan('deep')}>
                <HardDrive />
                全盘扫描
              </Button>
            </div>
            {data.bundled && !data.encoder && !cfg.privacy && (
              <button className="inline-link" onClick={() => open('settings')}>
                启用视频封面与解码增强
              </button>
            )}
          </div>
        ) : !list.length ? (
          <Empty
            icon={SearchX}
            title={cat.items.length ? '没有符合条件的视频' : '没有找到可读取的视频'}
            hint={cat.items.length ? '试试切换分类或清除筛选' : '可以在扫描范围内添加你的聊天文件夹。'}
          >
            {cat.items.length ? (
              <Button variant="outline" onClick={reset}>
                清除筛选
              </Button>
            ) : (
              <Button onClick={() => open('scope')}>添加扫描目录</Button>
            )}
          </Empty>
        ) : (
          <VirtualList
            items={list}
            height={67}
            itemKey={(v) => v.id}
            reset={resetKey}
            render={(v, i) => {
              const checked = chosen.has(v.id)
              const group = filter === 'similar' ? v.similar : filter === 'duplicate' ? v.hash : ''
              return (
                <div
                  className={cn('app-row vm-grid', checked && 'checked', group && 'vm-grouped')}
                  onClick={(e) => activate(v, i, e)}
                >
                  <div className="vm-file">
                    {batch && (
                      <Checkbox
                        aria-label={'选择 ' + v.name}
                        checked={checked}
                        onClick={(e) => {
                          e.stopPropagation()
                          toggle(i, e.shiftKey)
                        }}
                      />
                    )}
                    <Thumb v={v} {...thumbProps} />
                    <button className="vm-ident" aria-label={'查看 ' + v.name} title={v.path}>
                      <b className="ellipsis">{v.name}</b>
                      <small className="ellipsis">
                        {group ? '组 ' + group.slice(0, 7) + ' · ' : ''}
                        {compactPath(v)}
                      </small>
                    </button>
                  </div>
                  <div title={v.evidence + ' ' + v.account} className={'vm-origin ellipsis v-' + v.kind}>
                    {kinds[v.kind]}
                  </div>
                  <span className="num vm-duration">{duration(v.duration)}</span>
                  <span className="num ellipsis">{bytes(v.size)}</span>
                  <span className="num vm-modified" title={dateTime(v.modified, true)}>
                    {dateTime(v.modified).split(' ')[0]}
                  </span>
                  <span
                    className={cn(
                      'ellipsis vm-status',
                      v.warning ? 'warn-text' : v.archived ? 'vm-ok' : v.eligible ? 'brand-text' : '',
                    )}
                    title={v.warning || v.archived || status(v)}
                  >
                    {status(v)}
                  </span>
                  <button
                    className={cn('vm-star', v.favorite && 'fav')}
                    disabled={scanning}
                    aria-pressed={v.favorite}
                    aria-label={(v.favorite ? '取消收藏 ' : '收藏 ') + v.name}
                    title={v.favorite ? '取消收藏' : '收藏'}
                    onClick={(e) => {
                      e.stopPropagation()
                      void edit([v], 'favorite', !v.favorite)
                    }}
                  >
                    <Star size={15} />
                  </button>
                </div>
              )
            }}
          />
        )}
      </div>
      {batch ? (
        <div className="batch-bar vm-batch">
          <span>
            已选 <b>{selected.length}</b> 项 · {bytes(sum(selected, (v) => v.size))}
          </span>
          <button className="inline-link" onClick={clear}>
            清空选择
          </button>
          <div className="spacer" />
          <Menu items={actions}>
            <Button disabled={!selected.length} variant="outline">
              <Layers />
              批量处理
            </Button>
          </Menu>
          <Button disabled={!selected.length} onClick={() => prepare('copy', selected)}>
            <Copy />
            复制到
          </Button>
        </div>
      ) : (
        <div className="table-foot vm-foot">
          <button
            className="vm-line"
            onClick={() => (scanning ? showSearch() : open('help'))}
            title={scanning ? '查看扫描进度' : '查看扫描范围和未收录项目'}
          >
            <ShieldCheck size={15} />
            <span className="ellipsis">
              {scanning
                ? '可搜索和播放，停止或完成后可整理'
                : cat.time
                  ? '已检查 ' +
                    cat.examined.toLocaleString() +
                    ' 个文件 · 跳过 ' +
                    (cat.skipped + cat.opaque) +
                    ' 项'
                  : '仅在本机识别和整理'}
            </span>
          </button>
          <div className="row gap-3">
            <button className="inline-link" disabled={scanning} onClick={() => analyze('duplicate')}>
              <Files size={14} />
              查找重复
            </button>
            <button className="inline-link" disabled={scanning} onClick={() => open('rules')}>
              <Settings2 size={14} />
              收纳规则
            </button>
          </div>
        </div>
      )}
      {panel && ['scope', 'rules', 'settings', 'transfer'].includes(panel) && (
        <Options
          data={data}
          initial={panel}
          close={close}
          reload={reload}
          onDone={(res, scanNow) => {
            previewCache.clear()
            replace(res)
            if (!scanNow) return exit()
            reset()
            void startSearch(res.config.sources.length ? 'custom' : 'quick')
          }}
        />
      )}
      {(panel === 'rename' || panel === 'tags') && (
        <Modal
          title={panel === 'rename' ? '智能重命名' : '设置视频标签'}
          close={close}
          footer={
            <Button
              onClick={() =>
                panel === 'rename'
                  ? prepare('rename', selected, value)
                  : edit(detail ? [detail] : selected, 'tags')
              }
            >
              {panel === 'rename' ? '预览新名称' : '保存标签'}
            </Button>
          }
        >
          <div className="vm-fields">
            <p>
              {panel === 'rename'
                ? '仅处理普通本地视频。名称由前缀、修改时间和内容指纹组成。'
                : '多个标签可用空格分隔。留空可清除原有标签。'}
            </p>
            <Input
              maxLength={panel === 'rename' ? 42 : 160}
              value={value}
              placeholder={panel === 'rename' ? '名称前缀（可选）' : '输入标签'}
              onChange={(e) => setValue(e.target.value)}
            />
          </div>
        </Modal>
      )}
      {detail && !panel && (
        <Modal
          title={detail.name}
          subtitle={info(detail)}
          close={() => inspect(undefined)}
          footer={
            <>
              <Button variant="outline" disabled={scanning} onClick={() => updateTags(detail)}>
                <Tag />
                标签
              </Button>
              <Button variant="outline" disabled={scanning} onClick={() => prepare('copy', [detail])}>
                <Copy />
                复制
              </Button>
              <Button disabled={!!detail.warning} onClick={() => play(detail)}>
                <Play />
                默认播放器
              </Button>
            </>
          }
        >
          <div className="vm-fields">
            {!cfg.privacy && <Thumb v={detail} {...thumbProps} large />}
            {detail.warning && <Note tone="warn">{detail.warning}</Note>}
            <div className="vm-box">
              <span>
                {detail.evidence} · {detail.format.toUpperCase() || '未知封装'}
              </span>
              <small>
                <bdi>{detail.path}</bdi>
              </small>
              {detail.archived && <small>收纳副本 · {detail.archived}</small>}
              {detail.tags && <small>标签 · {detail.tags}</small>}
              {detail.hash && <small>BLAKE3 · {detail.hash}</small>}
            </div>
            <div className="vm-chips">
              <Button variant="outline" size="sm" onClick={() => reveal(detail.path, true)}>
                <FolderOpen />
                打开位置
              </Button>
              <Button variant="outline" size="sm" onClick={() => copyText(detail.path)}>
                <Link2 />
                复制路径
              </Button>
              {detail.archived && (
                <Button size="sm" variant="outline" onClick={() => reveal(detail.archived, true)}>
                  查看副本
                </Button>
              )}
            </div>
          </div>
        </Modal>
      )}
      {plan && (
        <Modal
          title={modes[plan.mode] + '预览'}
          wide
          close={() => {
            preview(undefined)
            void safe({ op: 'videoDismiss' })
          }}
          subtitle={
            '将处理 ' +
            plan.entries.length +
            ' 项 · ' +
            bytes(plan.bytes) +
            ' · 跳过 ' +
            plan.skipped.length +
            ' 项'
          }
          footer={
            <>
              <Button
                variant="outline"
                onClick={() => {
                  preview(undefined)
                  void safe({ op: 'videoDismiss' })
                }}
              >
                取消
              </Button>
              <Button
                disabled={!plan.entries.length}
                variant={plan.mode === 'trash' ? 'destructive' : 'default'}
                onClick={accept}
              >
                {'确认' + modes[plan.mode]}
              </Button>
            </>
          }
        >
          <div className="vm-fields">
            <Note tone={['move', 'rename', 'trash'].includes(plan.mode) ? 'warn' : ''}>
              {['archive', 'copy'].includes(plan.mode)
                ? '复制后校验内容，保留原件。遇到同名文件会生成新名称，不会覆盖。'
                : '仅处理已核对的普通本地视频。聊天原件和来源不明的文件会跳过。'}
            </Note>
            <Review plan={plan} />
          </div>
        </Modal>
      )}
      {summary && (
        <Modal
          title={summary.stopped ? '操作已停止' : '视频处理结果'}
          close={() => report(undefined)}
          subtitle={
            '完成 ' +
            summary.success +
            ' 项，共 ' +
            summary.total +
            ' 项' +
            (summary.skipped ? ' · 预览跳过 ' + summary.skipped + ' 项' : '')
          }
        >
          <div className="vm-review">
            {summary.issues?.map((s) => (
              <div key={s.path}>
                {s.path}
                <small>{s.reason}</small>
              </div>
            ))}
          </div>
        </Modal>
      )}
      {panel === 'history' && (
        <Modal
          title="整理记录与撤回"
          subtitle="最近 100 份尚未撤回的文件操作。删除记录请前往回收站。"
          wide
          close={close}
        >
          <div className="vm-review">
            {data.receipts.length ? (
              data.receipts.map((t) => (
                <div className="vm-line" key={t.id}>
                  <div>
                    {modes[t.mode]} · {dateTime(t.time)}
                    <small>{t.step.from}</small>
                    <small>→ {t.step.to}</small>
                  </div>
                  <Button size="sm" variant="outline" onClick={() => undo(t)}>
                    <Undo2 />
                    撤回
                  </Button>
                </div>
              ))
            ) : (
              <p>暂无可撤回的记录</p>
            )}
          </div>
        </Modal>
      )}
      {panel === 'space' && (
        <Modal title="视频占用" subtitle="按索引中的视频文件大小统计，收纳目录不重复扫描" close={close}>
          <div className="vm-fields">
            <VideoUsage items={cat.items} />
            <Button
              variant="outline"
              onClick={() => {
                close()
                reset()
                show('large')
              }}
            >
              查看大视频
            </Button>
            <Button
              disabled={scanning}
              onClick={() => {
                close()
                void analyze('duplicate')
              }}
            >
              查找重复视频
            </Button>
          </div>
        </Modal>
      )}
      {panel === 'help' && (
        <Modal title="本次扫描" close={close}>
          <div className="vm-fields">
            <p>{cat.time ? dateTime(cat.time, true) + ' · ' + cat.roots + ' 个扫描位置' : '还没有扫描'}</p>
            <p>
              未能读取 {cat.skipped} 项，另有 {cat.opaque}{' '}
              个未知格式的缓存候选。隐私排除、系统目录和链接不在统计内。
            </p>
            <p>
              索引与收藏保存在本机。来源以已知目录结构和手动映射为准。加密、分片或未下载的聊天视频无法保证识别。可在隐私与组件中启用
              FFmpeg。
            </p>
            <Button onClick={() => open('scope')}>管理扫描范围</Button>
            <Button variant="outline" onClick={() => open('settings')}>
              隐私与组件
            </Button>
          </div>
        </Modal>
      )}
    </>
  )
}
