import {
  lazy,
  Suspense,
  useId,
  useMemo,
  useState,
  useRef,
  useEffect,
  useDeferredValue,
  type MouseEvent,
} from 'react'
import {
  getCoreRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type SortingState,
} from '@tanstack/react-table'
import { motion, AnimatePresence } from 'motion/react'
import {
  Settings2,
  FolderSync,
  HardDrive,
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  Boxes,
  CheckSquare,
  Copy,
  Ellipsis,
  FolderOpen,
  FolderSearch2,
  Info,
  ListFilter,
  LoaderCircle,
  RefreshCw,
  ScanSearch,
  ShieldCheck,
  Trash2,
  Unplug,
  X,
  BookOpen,
  Layers,
  Database,
  PackageMinus,
  ShieldAlert,
  SearchX,
} from 'lucide-react'
import {
  beginMove,
  beginTransfer,
  useAZ,
  set,
  go,
  refresh,
  plan,
  browse,
  registration,
  copyText,
  reveal,
  toast,
} from '@/lib/state'
import { bytes, cn, kindText, locked, visible, recent, sum } from '@/lib/utils'
import type { AppInfo, Tab } from '@/lib/types'
import {
  Button,
  Checkbox,
  Count,
  Empty,
  Export,
  Glyph,
  IconButton,
  Loading,
  Menu,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
  type MenuItem,
  spring,
} from '@/components/common'
import { SectionHeader } from '@/components/SectionHeader'

const RecycleBin = lazy(() => import('./RecycleBin'))

type LibraryTab = Tab | 'recycle'
const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })
const columns: ColumnDef<AppInfo>[] = [
  { accessorKey: 'name', sortingFn: (a, b) => collator.compare(a.original.name, b.original.name) },
  { accessorKey: 'bytes', sortDescFirst: true },
  { accessorKey: 'version', sortingFn: (a, b) => collator.compare(a.original.version, b.original.version) },
  { accessorKey: 'installed', sortDescFirst: true },
]
const labels: Record<string, string> = {
  name: '应用名称',
  bytes: '占用大小',
  installed: '安装日期',
  version: '版本',
}
const memory: { tab: LibraryTab; query: string; sort: SortingState } = {
  tab: 'all',
  query: '',
  sort: [{ id: 'name', desc: false }],
}
export function libraryFocus(tab: LibraryTab = 'all', query = '') {
  memory.tab = tab
  memory.query = query
  go('library')
  window.dispatchEvent(new CustomEvent('library-search', { detail: { query, tab } }))
}
export function appMenu(app: AppInfo): MenuItem[] {
  const can = !locked(app),
    desktop = app.kind === 'desktop'
  const normal = can && app.kind !== 'portable' && !app.issue
  return [
    { label: '软件详情', icon: Info, run: () => set({ detail: app }) },
    { label: '查看软件家族', icon: Boxes, run: () => set({ familySeed: [app.id] }) },
    { label: '分析占用与关联', icon: ScanSearch, run: () => plan([app.id], 'analyse') },
    { label: '备份资料', icon: FolderSync, run: () => beginTransfer([app.id]) },
    { label: '同机换盘', icon: HardDrive, run: () => beginMove([app.id]) },
    { label: '仅清理缓存', icon: Layers, disabled: !can, run: () => plan([app.id], 'cache') },
    {
      label: '重置软件设置',
      icon: Settings2,
      disabled: !can || !desktop,
      run: () => plan([app.id], 'reset'),
    },
    { label: '打开安装目录', icon: FolderOpen, disabled: !app.location, run: () => reveal(app.location) },
    { label: '查看注册表项', icon: Database, disabled: !app.registry, run: () => registration(app.id) },
    {
      label: '复制登记路径',
      icon: Copy,
      disabled: !app.registry && !app.package,
      run: () => copyText(app.registry || app.package),
    },
    '-',
    {
      label: app.kind === 'store' ? '卸载商店应用' : '普通卸载',
      icon: PackageMinus,
      disabled: !normal,
      run: () => plan([app.id], 'normal'),
    },
    {
      label: '强制移除',
      icon: Trash2,
      danger: true,
      disabled: !can || app.kind === 'store',
      run: () => plan([app.id], 'force'),
    },
    {
      label: '仅移除失效登记',
      icon: Unplug,
      danger: true,
      disabled: !can || !desktop || !app.invalid || app.msi,
      run: () => plan([app.id], 'entry'),
    },
  ]
}

export default function Library() {
  const categoryId = useId()
  const apps = useAZ((s) => s.apps),
    settings = useAZ((s) => s.settings)
  const refreshing = useAZ((s) => s.refreshing),
    loading = useAZ((s) => s.loading),
    error = useAZ((s) => s.loadError)
  const [query, setQuery] = useState(memory.query),
    queryForList = useDeferredValue(query)
  const [tab, selectTab] = useState<LibraryTab>(memory.tab),
    [sorting, setSorting] = useState<SortingState>(memory.sort)
  const [batch, setBatch] = useState(false),
    [chosen, choose] = useState<string[]>([])
  const [filter, filterBy] = useState('all')
  useEffect(() => {
    const onSearch = (e: Event) => {
      const { query, tab } = (e as CustomEvent<{ query: string; tab: LibraryTab }>).detail
      setQuery(query)
      selectTab(tab)
      filterBy('all')
      setBatch(false)
      choose([])
    }
    window.addEventListener('library-search', onSearch)
    return () => window.removeEventListener('library-search', onSearch)
  }, [])
  const last = useRef(-1),
    input = useRef<HTMLInputElement>(null)
  useEffect(() => {
    memory.tab = tab
    memory.sort = sorting
    memory.query = query
  }, [tab, sorting, query])
  function changeTab(v: LibraryTab) {
    if (v !== tab && (v === 'recycle' || tab === 'recycle')) {
      setBatch(false)
      choose([])
    }
    selectTab(v)
    filterBy('all')
    last.current = -1
  }
  function toggleBatch() {
    setBatch(!batch)
    choose([])
    last.current = -1
  }
  useEffect(() => {
    const handle = (e: KeyboardEvent) => {
      if (document.querySelector('[role=dialog],[role=alertdialog],[role=menu]')) return
      if (e.ctrlKey && e.key === 'Tab') {
        e.preventDefault()
        changeTab(tab === 'store' ? 'desktop' : 'store')
      } else if (tab === 'recycle') {
        return
      } else if (e.key === 'F5') {
        e.preventDefault()
        refresh(true)
      } else if (e.key === 'Escape' && batch) {
        toggleBatch()
      } else if (
        !e.ctrlKey &&
        !e.altKey &&
        !e.metaKey &&
        e.key.length === 1 &&
        !e.key.match(/\s/) &&
        !(e.target instanceof HTMLInputElement)
      ) {
        input.current?.focus()
      }
    }
    window.addEventListener('keydown', handle)
    return () => window.removeEventListener('keydown', handle)
  }, [batch, tab])
  const filtered = useMemo(
    () =>
      tab === 'recycle'
        ? []
        : apps.filter(
            (a) =>
              visible(a, tab, queryForList, settings.recent) &&
              (filter === 'all' ||
                (filter === 'broken' && a.kind === 'desktop' && a.issue && !locked(a)) ||
                (filter === 'traced' && a.traced) ||
                (filter === 'large' && a.bytes >= 1024 ** 3) ||
                (filter === 'system' && a.system) ||
                (filter === 'hidden' && a.hidden)),
          ),
    [apps, tab, queryForList, settings.recent, filter],
  )
  const table = useReactTable({
    data: filtered,
    columns,
    state: { sorting },
    onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    enableSortingRemoval: false,
    getRowId: (a) => a.id,
  })
  const rows = table.getRowModel().rows
  const available = useMemo(() => filtered.filter((a) => !locked(a)).map((a) => a.id), [filtered])
  const availableSet = useMemo(() => new Set(available), [available])
  const byId = useMemo(() => new Map(apps.map((a) => [a.id, a])), [apps])
  const selected = chosen.map((id) => byId.get(id)).filter((a): a is AppInfo => !!a && !locked(a))
  const selectedIds = selected.map((a) => a.id)
  const checkedInList = selectedIds.filter((id) => availableSet.has(id)).length
  const selectAll = () => {
    if (checkedInList === available.length || (selectedIds.length === 500 && checkedInList))
      choose(selectedIds.filter((id) => !availableSet.has(id)))
    else {
      const next = new Set([...selectedIds, ...rows.filter((r) => !locked(r.original)).map((r) => r.id)])
      if (next.size > 500) toast('单批最多处理 500 款，已按当前顺序选择前 500 款')
      choose(Array.from(next).slice(0, 500))
    }
  }
  const toggle = (app: AppInfo, index: number, shift = false) => {
    if (locked(app)) return
    const range =
      shift && last.current >= 0
        ? rows
            .slice(Math.min(last.current, index), Math.max(last.current, index) + 1)
            .filter((r) => !locked(r.original))
            .map((r) => r.id)
        : [app.id]
    if (chosen.includes(app.id)) choose((ids) => ids.filter((id) => !range.includes(id)))
    else {
      const next = new Set([...chosen, ...range])
      if (next.size > 500) toast('单批最多处理 500 款')
      choose([...next].slice(0, 500))
    }
    last.current = index
  }
  function rowAction(a: AppInfo, index: number, e?: MouseEvent) {
    if (e?.ctrlKey || e?.shiftKey || batch) {
      setBatch(true)
      toggle(a, index, e?.shiftKey)
    } else {
      set({ detail: a })
    }
  }
  const regular = selected.every((a) => !a.issue && a.kind !== 'portable')
  const totalBytes = useMemo(() => sum(filtered, (a) => a.bytes), [filtered])
  const maxBytes = useMemo(() => filtered.reduce((n, a) => Math.max(a.bytes, n), 1), [filtered])
  const protectOnly = tab === 'protected'
  const status =
    filter === 'all'
      ? '筛选软件'
      : filter === 'broken'
        ? '卸载异常'
        : filter === 'traced'
          ? '跟踪过'
          : filter === 'system'
            ? '系统组件'
            : filter === 'hidden'
              ? '隐藏项目'
              : '大于 1 GB'
  const options: [LibraryTab, string][] = [
    ['all', '全部软件'],
    ['desktop', '桌面程序'],
    ['store', '商店应用'],
    ['recycle', '回收站'],
    ['portable', '绿色软件'],
    ['recent', '最近安装'],
    ['protected', '系统与隐藏'],
  ]
  const categories = (
    <Tabs<LibraryTab> cursorId={categoryId} value={tab} change={changeTab} options={options} />
  )
  if (tab === 'recycle') {
    return (
      <Suspense fallback={<Loading text="正在打开回收站…" />}>
        <RecycleBin categories={categories} />
      </Suspense>
    )
  }
  const clear = () => {
    setQuery('')
    filterBy('all')
    selectTab('all')
  }
  const rowHeight = settings.compact ? 48 : 63
  return (
    <>
      <SectionHeader
        page="library"
        subtitle={
          <>
            <span>
              已列出{' '}
              <b>
                <Count value={rows.length} />
              </b>{' '}
              款应用
            </span>
            <i className="small-dot" />
            <span title="来自软件登记信息，实际占用请查看空间分析">
              登记大小 <b>{bytes(totalBytes, '—')}</b>
            </span>
            {refreshing && (
              <span className="row gap-1">
                <LoaderCircle size={12} className="spin" />
                刷新中
              </span>
            )}
          </>
        }
        actions={
          <>
            <SearchField
              value={query}
              inputRef={input}
              onChange={setQuery}
              hotkey
              placeholder="搜索名称、发布者或路径"
            />
            <IconButton
              className="outlined"
              label="刷新清单  F5"
              disabled={refreshing}
              onClick={() => refresh(true)}
            >
              <RefreshCw className={refreshing ? 'spin' : ''} size={16} />
            </IconButton>
            <Export type="apps" ids={rows.map((r) => r.id)} small />
          </>
        }
      />
      {error && <Note tone="warn">{error}</Note>}
      <div className="bar library-bar">
        {categories}
        <div className="row gap-2 library-actions">
          <Menu
            items={[
              { label: '按厂商分组', icon: Boxes, run: () => set({ familySeed: [] }) },
              { label: '清理规则', icon: Layers, run: () => set({ ruleSeed: '' }) },
              '-',
              { label: '所有大小和状态', icon: Boxes, run: () => filterBy('all') },
              {
                label: '卸载程序异常',
                icon: ShieldAlert,
                run: () => {
                  filterBy('broken')
                  selectTab('desktop')
                },
              },
              {
                label: '有安装跟踪',
                icon: BookOpen,
                run: () => {
                  filterBy('traced')
                  selectTab('all')
                },
              },
              { label: '大于 1 GB', icon: Database, run: () => filterBy('large') },
              '-',
              {
                label: '只看系统组件',
                icon: ShieldCheck,
                run: () => {
                  filterBy('system')
                  selectTab('protected')
                },
              },
              {
                label: '只看隐藏项目',
                icon: Boxes,
                run: () => {
                  filterBy('hidden')
                  selectTab('protected')
                },
              },
            ]}
          >
            <Button
              size="icon-sm"
              variant="ghost"
              className={filter !== 'all' ? 'active-filter' : ''}
              title={status}
              aria-label={status}
            >
              <ListFilter size={16} />
            </Button>
          </Menu>
          <Button
            variant={batch ? 'secondary' : 'outline'}
            size="sm"
            className="batch-trigger"
            onClick={toggleBatch}
          >
            {batch ? <X /> : <CheckSquare />}
            {batch ? '退出多选' : '批量操作'}
          </Button>
        </div>
      </div>
      {filter !== 'all' && (
        <div className="row gap-2 filter-notice">
          <button className="inline-link" aria-label={'取消筛选 ' + status} onClick={() => filterBy('all')}>
            {status}
            <X size={13} />
          </button>
        </div>
      )}
      <div className={cn('data-table', batch && 'selecting')}>
        <div className="library-grid list-header">
          {table.getFlatHeaders().map((h) => (
            <div className="column-label" key={h.id}>
              {batch && h.id === 'name' && (
                <Checkbox
                  aria-label="选择当前筛选"
                  checked={checkedInList > 0 && (checkedInList === available.length || 'indeterminate')}
                  onCheckedChange={selectAll}
                  disabled={!available.length}
                />
              )}
              <button
                onClick={h.column.getToggleSortingHandler()}
                aria-label={'按' + labels[h.id] + '排序'}
                className={h.column.getIsSorted() ? 'sorted' : ''}
              >
                {labels[h.id]}
                {h.column.getIsSorted() === 'asc' ? (
                  <ArrowUp />
                ) : h.column.getIsSorted() === 'desc' ? (
                  <ArrowDown />
                ) : (
                  <ArrowUpDown />
                )}
              </button>
            </div>
          ))}
          <div className="op-heading">操作</div>
        </div>
        {loading ? (
          <Loading text="正在读取本机软件…" />
        ) : rows.length === 0 ? (
          <Empty
            icon={tab === 'portable' ? FolderSearch2 : SearchX}
            title={tab === 'portable' && !query ? '还没有发现绿色软件' : '没有符合条件的应用'}
            hint={
              tab === 'portable' && !query
                ? '扫描常用目录，或直接拖入一个 EXE、快捷方式或文件夹'
                : '可以更换关键词或清除筛选条件'
            }
          >
            {tab === 'portable' && !query ? (
              <div className="row gap-2">
                <Button variant="outline" onClick={() => browse('folder')}>
                  选择文件夹
                </Button>
                <Button onClick={() => go('discover')}>查找绿色软件</Button>
              </div>
            ) : (
              <Button variant="outline" onClick={clear}>
                清除筛选
              </Button>
            )}
          </Empty>
        ) : (
          <VirtualList
            items={rows}
            height={rowHeight}
            itemKey={(r) => r.id}
            reset={tab + queryForList + filter + JSON.stringify(sorting)}
            render={(row, index) => {
              const a = row.original,
                checked = chosen.includes(a.id),
                readonly = locked(a)
              const normal = !readonly && a.kind !== 'portable' && !a.issue
              const special = readonly
                ? '已保护'
                : a.kind === 'portable'
                  ? '分析'
                  : a.invalid
                    ? '失效登记'
                    : a.issue
                      ? '查看'
                      : '卸载'
              return (
                <div
                  className={cn('library-grid app-row', checked && batch && 'checked')}
                  onClick={(e) => rowAction(a, index, e)}
                  onContextMenu={(e) => {
                    e.preventDefault()
                    e.currentTarget
                      .querySelector<HTMLButtonElement>('.more-btn')
                      ?.dispatchEvent(new PointerEvent('pointerdown', { button: 0, bubbles: true }))
                  }}
                >
                  <div className="app-ident">
                    {batch && (
                      <Checkbox
                        checked={checked}
                        disabled={readonly}
                        aria-label={'选择 ' + a.name}
                        onClick={(e) => {
                          e.stopPropagation()
                          toggle(a, index, e.shiftKey)
                        }}
                      />
                    )}
                    <Glyph app={a} size={settings.compact ? 29 : 36} />
                    <button
                      className="app-label"
                      type="button"
                      aria-label={'查看 ' + a.name}
                      title={a.name + (a.location ? '\n' + a.location : '')}
                    >
                      <div className="row gap-2">
                        <strong className="ellipsis">{a.name}</strong>
                        {a.traced && <Pill tone="good">已跟踪</Pill>}
                        {a.changed && recent(a, settings.recent) && <Pill tone="brand">{a.changed}</Pill>}
                      </div>
                      <span className="ellipsis">{a.publisher || kindText[a.kind]}</span>
                    </button>
                  </div>
                  <div className="app-size" title={a.bytes ? '登记大小' : '未登记大小，可在占用分析中实测'}>
                    {bytes(a.bytes, '—')}
                    {a.bytes > 0 && (
                      <div className="size-bar">
                        <div
                          style={{
                            width: Math.max(3, Math.min(100, Math.sqrt(a.bytes / maxBytes) * 100)) + '%',
                          }}
                        />
                      </div>
                    )}
                  </div>
                  <div className="ellipsis muted version-cell" title={a.version}>
                    {a.version || '—'}
                  </div>
                  <div
                    className="date-cell"
                    title={
                      a.dateSource === 'registry'
                        ? '未登记安装日期，显示卸载登记的最后修改时间'
                        : '软件安装日期'
                    }
                  >
                    {a.dateSource === 'registry' && <span className="approx">≈</span>}
                    {a.installed || '—'}
                    {recent(a, settings.recent) && <span className="new-dot" title="近期安装或变化" />}
                  </div>
                  <div className="app-actions" onClick={(e) => e.stopPropagation()}>
                    {batch ? (
                      <IconButton label={'查看详情 ' + a.name} onClick={() => set({ detail: a })}>
                        <Info size={16} />
                      </IconButton>
                    ) : (
                      <>
                        <motion.button
                          className={cn(
                            'row-primary',
                            readonly && 'protected',
                            !!a.issue && !readonly && a.kind === 'desktop' && 'repair',
                          )}
                          whileTap={{ scale: 0.94 }}
                          title={a.blocked || a.issue || '查看卸载预演'}
                          aria-label={(special === '查看' ? '查看原因' : special) + ' ' + a.name}
                          onClick={() =>
                            normal
                              ? plan([a.id], 'normal')
                              : readonly || (a.issue && a.kind === 'desktop')
                                ? set({ detail: a })
                                : plan([a.id], 'analyse')
                          }
                        >
                          {readonly && <ShieldCheck size={13} />}
                          {special}
                        </motion.button>
                        <Menu items={appMenu(a)}>
                          <button className="icon-btn more-btn" aria-label={a.name + ' 更多操作'}>
                            <Ellipsis size={18} />
                          </button>
                        </Menu>
                      </>
                    )}
                  </div>
                </div>
              )
            }}
          />
        )}
      </div>
      <AnimatePresence initial={false} mode="wait">
        {batch ? (
          <motion.div
            key="multi"
            className="batch-bar"
            initial={{ y: 18, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            exit={{ y: 12, opacity: 0 }}
            transition={spring}
          >
            <div>
              已选 <b>{selected.length}</b> 款 <span> · {bytes(sum(selected, (a) => a.bytes))}</span>
            </div>
            <button className="inline-link" onClick={() => choose([])}>
              清空
            </button>
            <div className="spacer" />
            <Menu
              items={[
                { label: '备份资料', icon: FolderSync, run: () => beginTransfer(selectedIds) },
                { label: '批量换盘', icon: HardDrive, run: () => beginMove(selectedIds) },
                {
                  label: '自定义显示分组',
                  icon: Boxes,
                  disabled: selectedIds.length < 2,
                  run: () => set({ familySeed: selectedIds }),
                },
                { label: '占用与影响分析', icon: ScanSearch, run: () => plan(selectedIds, 'analyse') },
                { label: '仅清理缓存', icon: Layers, run: () => plan(selectedIds, 'cache') },
                {
                  label: '仅移除失效登记',
                  icon: Unplug,
                  disabled: selected.some((a) => !a.invalid || a.msi || a.kind !== 'desktop'),
                  run: () => plan(selectedIds, 'entry'),
                },
                {
                  label: '批量强制移除',
                  icon: Trash2,
                  danger: true,
                  disabled: selected.some((a) => a.kind === 'store'),
                  run: () => plan(selectedIds, 'force'),
                },
              ]}
            >
              <Button variant="outline" disabled={!selected.length}>
                更多操作
                <Ellipsis />
              </Button>
            </Menu>
            <Button
              disabled={!selected.length || !regular}
              title={!regular ? '所选项含无卸载器的程序，请使用更多操作' : '逐个执行原厂卸载'}
              onClick={() => plan(selectedIds, 'normal')}
            >
              <PackageMinus />
              批量卸载
            </Button>
          </motion.div>
        ) : (
          <motion.div
            key="normal"
            className="table-foot"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
          >
            <div className="row gap-1.5">
              <ShieldCheck size={14} />
              {protectOnly ? '系统组件与隐藏条目默认只读' : '卸载前预演 · 受保护内容自动排除'}
            </div>
            <span>
              按住 <kbd>Ctrl</kbd> 或 <kbd>Shift</kbd> 多选
            </span>
          </motion.div>
        )}
      </AnimatePresence>
    </>
  )
}
