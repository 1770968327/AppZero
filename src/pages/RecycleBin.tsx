import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { motion, AnimatePresence } from 'motion/react'
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  CheckSquare,
  CheckCheck,
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  File,
  FileArchive,
  FileImage,
  FileText,
  Folder,
  FolderOpen,
  Files,
  Info,
  ListFilter,
  RefreshCw,
  RotateCcw,
  SearchX,
  Trash2,
  X,
} from 'lucide-react'
import { ask, bump, copyText, get, safe, toast, useAZ } from '@/lib/state'
import { bytes, cn, dateTime, sum } from '@/lib/utils'
import {
  Button,
  Checkbox,
  Empty,
  IconButton,
  Loading,
  Menu,
  Modal,
  Note,
  SearchField,
  VirtualList,
  spring,
} from '@/components/common'
import { SectionHeader } from '@/components/SectionHeader'
import {
  applyBin,
  batchSize,
  columns,
  original,
  useRecycleBin,
  type BinMode,
  type BinReport,
  type RecycledItem,
} from './useRecycleBin'
import './RecycleBin.css'

function FileMark({ item }: { item: RecycledItem }) {
  const ext = item.name.split('.').pop()?.toLowerCase()
  const [Icon, kind] = item.folder
    ? ([Folder, 'folder'] as const)
    : /^(png|jpe?g|gif|webp|bmp|svg|heic)$/.test(ext || '')
      ? ([FileImage, 'image'] as const)
      : /^(zip|rar|7z|tar|gz)$/.test(ext || '')
        ? ([FileArchive, 'archive'] as const)
        : /^(txt|docx?|xlsx?|md|pdf|pptx?)$/.test(ext || '')
          ? ([FileText, 'text'] as const)
          : ([File, 'file'] as const)
  return (
    <span className={'bin-mark ' + kind} aria-hidden>
      <Icon size={19} strokeWidth={1.8} />
    </span>
  )
}
const sizeOf = (item: RecycledItem) => (item.bytes == null ? '—' : bytes(item.bytes))
function sizeLabel(list: RecycledItem[]) {
  const known = sum(list, (r) => r.bytes ?? 0)
  return list.some((item) => item.bytes === null)
    ? known
      ? '至少 ' + bytes(known)
      : '大小未知'
    : bytes(known)
}
const filters = { all: '全部项目', file: '只看文件', folder: '只看文件夹' }

// Keep all paths reviewable without mounting an unbounded number of rows.
function BinReview({
  entries,
  whole,
  issues,
}: {
  entries: RecycledItem[]
  whole?: boolean
  issues?: BinReport['issues']
}) {
  const [page, setPage] = useState(0)
  const errors = useMemo(() => issues && new Map(issues.map((issue) => [issue.id, issue.message])), [issues])
  const list = useMemo(
    () => (errors ? entries.filter((row) => errors.has(row.id)) : entries),
    [entries, errors],
  )
  const unit = errors ? '页' : '批'
  const batches = Math.ceil(list.length / batchSize)
  const start = page * batchSize
  return (
    <>
      <div
        key={page}
        className="confirm-list bin-confirm"
        tabIndex={0}
        aria-label={errors ? '未完成项目' : '待处理项目'}
      >
        {list.slice(start, start + batchSize).map((item) => (
          <div key={item.id}>
            <bdi>{original(item)}</bdi>
            {errors ? (
              <small className="warn-text">{errors.get(item.id)}</small>
            ) : (
              <small>
                {item.folder ? '文件夹及全部内容' : '文件'} · {sizeOf(item)} · 删除于{' '}
                {dateTime(item.deleted, true)}
              </small>
            )}
          </div>
        ))}
      </div>
      <div className="row bin-review-total">
        <strong>
          {errors ? '未完成' : whole ? '共' : '已选'} {list.length} 项 · {sizeLabel(list)}
        </strong>
        {batches > 1 && (
          <div className="row gap-1">
            <IconButton label={'查看上一' + unit} disabled={page === 0} onClick={() => setPage(page - 1)}>
              <ChevronLeft size={16} />
            </IconButton>
            <span aria-live="polite">
              第 {page + 1} / {batches} {unit}
            </span>
            <IconButton
              label={'查看下一' + unit}
              disabled={page === batches - 1}
              onClick={() => setPage(page + 1)}
            >
              <ChevronRight size={16} />
            </IconButton>
          </div>
        )}
      </div>
    </>
  )
}

export default function RecycleBin({ categories }: { categories: ReactNode }) {
  const bin = useRecycleBin()
  const { rows, selected, available, chosen, batch, query, filter, sort, error, refreshing } = bin
  const compact = useAZ((s) => s.settings.compact)
  const lab = useAZ((s) => s.info?.lab)
  const input = useRef<HTMLInputElement>(null)
  const [detail, show] = useState<RecycledItem>()
  const [summary, report] = useState<{ result: BinReport; list: RecycledItem[]; label: string }>()
  const hidden = bin.all.length - available.length
  const allSelected = selected.length > 0 && selected.length === available.length
  const disabled = !!error || refreshing
  const narrowed = !!query || filter !== 'all'
  const reset = () => {
    bin.search('')
    bin.filterBy('all')
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (get().busy || document.querySelector('[role=dialog],[role=alertdialog],[role=menu]')) return
      if (e.key === 'F5') {
        e.preventDefault()
        void bin.reload()
      } else if (e.key === 'Escape' && batch) bin.toggleBatch()
      else if (!(e.target instanceof HTMLInputElement)) {
        if (e.ctrlKey && e.key.toLowerCase() === 'a') {
          e.preventDefault()
          if (!allSelected && !disabled) bin.selectAll()
        } else if (!e.ctrlKey && !e.altKey && !e.metaKey && e.key.length === 1 && e.key.trim())
          input.current?.focus()
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  const act = async (list: RecycledItem[], mode: BinMode, whole = false) => {
    if (!list.length || disabled || get().busy || list.some((i) => i.blocked)) return
    const purge = mode === 'delete'
    const label = purge ? '永久删除' : '恢复'
    const title = whole
      ? purge
        ? '清空回收站？'
        : '全部恢复到原位置？'
      : label + (list.length === 1 ? '这个项目' : '这 ' + list.length + ' 项') + '？'
    const yes = await ask(
      title,
      <>
        <p>
          {whole && hidden > 0 && <strong className="warn-text">含筛选外的 {hidden} 项。</strong>}
          {purge
            ? whole
              ? '将永久删除以下所有项目及文件夹内容，不留备份，无法撤销。'
              : '将从 Windows 回收站永久删除所选内容，净空不会保留副本，操作无法撤销。'
            : '将恢复到下列原位置。缺失的父目录会重新创建，已有同名项目会跳过。'}
          {whole && bin.excluded > 0 && `另有 ${bin.excluded} 项无法核验，将跳过。`}
          {list.length > batchSize && `确认后自动分 ${Math.ceil(list.length / batchSize)} 批处理。`}
        </p>
        <BinReview entries={list} whole={whole} />
      </>,
      purge ? (whole ? '确认清空' : '永久删除') : '确认恢复',
      purge,
    )
    if (!yes) return
    const result = await applyBin(list, mode)
    bin.afterWrite(result)
    if (!result) return
    bump()
    if (result.stopped || result.issues.length) report({ result, list, label })
    else
      toast(
        '已' +
          label +
          ' ' +
          result.succeeded.length +
          ' 项' +
          (whole && bin.excluded ? `，跳过 ${bin.excluded} 项` : ''),
      )
  }
  const count = rows.length
  return (
    <>
      <SectionHeader
        page="library"
        subtitle={
          <>
            <span className="row gap-1.5">
              <Trash2 size={14} />
              Windows 回收站
            </span>
            {!bin.pending && !error && (
              <>
                <i className="small-dot" />
                <span>
                  {narrowed ? '筛选出 ' : ''}
                  <b>{count.toLocaleString()}</b> 项
                </span>
                <i className="small-dot" />
                <b>{sizeLabel(rows)}</b>
              </>
            )}
          </>
        }
        actions={
          <>
            <SearchField
              value={query}
              onChange={bin.search}
              inputRef={input}
              hotkey
              placeholder="搜索名称或原位置"
            />
            <IconButton
              className="outlined"
              label="刷新回收站 F5"
              disabled={refreshing}
              onClick={() => bin.reload()}
            >
              <RefreshCw size={16} className={refreshing ? 'spin' : ''} />
            </IconButton>
            <IconButton
              className="outlined"
              label="打开系统回收站"
              disabled={lab}
              onClick={() => safe({ op: 'recycleOpen' })}
            >
              <ExternalLink size={16} />
            </IconButton>
          </>
        }
      />
      <div className="bar library-bar">
        {categories}
        <div className="row library-actions">
          <Menu
            items={(['all', 'file', 'folder'] as const).map((k, i) => ({
              label: filters[k],
              icon: [Files, File, FolderOpen][i],
              run: () => bin.filterBy(k),
            }))}
          >
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="筛选回收站"
              title={filters[filter]}
              className={filter === 'all' ? '' : 'active-filter'}
            >
              <ListFilter />
            </Button>
          </Menu>
          <Button
            className="batch-trigger"
            title="按住 Ctrl 或 Shift 多选，Ctrl+A 全选"
            variant={batch ? 'secondary' : 'outline'}
            size="sm"
            onClick={bin.toggleBatch}
          >
            {batch ? <X /> : <CheckSquare />}
            {batch ? '退出多选' : '批量操作'}
          </Button>
        </div>
      </div>
      {filter !== 'all' && (
        <div className="row filter-notice">
          <button className="inline-link" onClick={() => bin.filterBy('all')}>
            {filters[filter]}
            <X size={13} />
          </button>
        </div>
      )}
      {error && (
        <Note tone="warn" className="bin-warning">
          同步失败，操作已暂停。{error}
        </Note>
      )}
      <div className={cn('data-table bin-table', batch && 'selecting')}>
        <div className="bin-grid list-header">
          <div className="column-label">
            {batch && (
              <Checkbox
                aria-label="选择当前筛选"
                disabled={!available.length || disabled}
                checked={selected.length > 0 && (allSelected || 'indeterminate')}
                onCheckedChange={bin.selectAll}
              />
            )}
            {(['name', 'from'] as const).map((id, i) => (
              <div key={id} className="row gap-1">
                {!!i && <span className="muted">/</span>}
                <SortButton id={id} sort={sort} order={bin.order} />
              </div>
            ))}
          </div>
          {(['bytes', 'deleted'] as const).map((id) => (
            <div className="column-label" key={id}>
              <SortButton id={id} sort={sort} order={bin.order} />
            </div>
          ))}
          <div className="op-heading">操作</div>
        </div>
        {bin.pending ? (
          <Loading text="正在同步 Windows 回收站…" />
        ) : !count ? (
          <Empty
            icon={error ? RefreshCw : narrowed ? SearchX : Trash2}
            title={
              error
                ? '暂时无法读取回收站'
                : narrowed
                  ? '没有符合条件的项目'
                  : bin.skipped
                    ? '暂无可读取的项目'
                    : '回收站是空的'
            }
            hint={
              error
                ? '请确认磁盘已连接后重试。'
                : narrowed
                  ? '可以更换关键词或清除筛选。'
                  : '移入 Windows 回收站的文件和文件夹会显示在这里。'
            }
          >
            {error ? (
              <Button variant="outline" onClick={() => bin.reload()}>
                重新读取
              </Button>
            ) : (
              narrowed && (
                <Button variant="outline" onClick={reset}>
                  清除筛选
                </Button>
              )
            )}
          </Empty>
        ) : (
          <VirtualList
            items={rows}
            height={compact ? 53 : 65}
            itemKey={(r) => r.id}
            reset={[query, filter, sort.key, sort.desc].join('/')}
            render={(row, index) => {
              const checked = chosen.has(row.id)
              return (
                <div
                  className={cn('app-row bin-grid', checked && 'checked')}
                  onClick={(e) =>
                    batch || e.ctrlKey || e.shiftKey ? bin.toggle(row, index, e.shiftKey) : show(row)
                  }
                >
                  <div className="app-ident">
                    {batch && (
                      <Checkbox
                        checked={checked}
                        disabled={row.blocked || disabled}
                        aria-label={'选择 ' + row.name}
                        onClick={(e) => {
                          e.stopPropagation()
                          bin.toggle(row, index, e.shiftKey)
                        }}
                      />
                    )}
                    <FileMark item={row} />
                    <button
                      className="app-label"
                      title={original(row)}
                      aria-label={(batch ? '勾选 ' : '查看 ') + row.name}
                    >
                      <strong className="ellipsis">
                        <bdi>{row.name}</bdi>
                      </strong>
                      <span className="ellipsis">
                        <bdi>{row.from}</bdi>
                      </span>
                    </button>
                  </div>
                  <div className="app-size ellipsis" title={sizeOf(row)}>
                    {sizeOf(row)}
                  </div>
                  <time className="bin-date num" title={dateTime(row.deleted, true)}>
                    {dateTime(row.deleted)
                      .split(' ')
                      .map((part, i) => (
                        <span key={i}>{part}</span>
                      ))}
                  </time>
                  <div className="app-actions" onClick={(e) => e.stopPropagation()}>
                    {batch || row.blocked ? (
                      <IconButton label={'查看详情 ' + row.name} onClick={() => show(row)}>
                        <Info size={16} />
                      </IconButton>
                    ) : (
                      <>
                        <motion.button
                          className="row-primary"
                          whileTap={{ scale: 0.96 }}
                          aria-label={'恢复 ' + row.name}
                          disabled={disabled}
                          onClick={() => act([row], 'restore')}
                        >
                          <RotateCcw size={13} />
                          恢复
                        </motion.button>
                        <IconButton
                          className="bin-remove"
                          disabled={disabled}
                          label={'永久删除 ' + row.name}
                          onClick={() => act([row], 'delete')}
                        >
                          <Trash2 size={16} />
                        </IconButton>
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
            key="batch"
            className="batch-bar bin-batch"
            initial={{ y: 12, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            exit={{ y: 10, opacity: 0 }}
            transition={spring}
          >
            <span>
              已选 <b>{selected.length}</b> 项 · {sizeLabel(selected)}
            </span>
            <button className="inline-link" disabled={!selected.length} onClick={bin.clear}>
              清空选择
            </button>
            <div className="spacer" />
            <Button
              variant="outline"
              className="bin-remove"
              disabled={!selected.length || disabled}
              onClick={() => act(selected, 'delete')}
            >
              <Trash2 />
              永久删除
            </Button>
            <Button disabled={!selected.length || disabled} onClick={() => act(selected, 'restore')}>
              <RotateCcw />
              批量恢复
            </Button>
          </motion.div>
        ) : (
          <motion.div
            key="foot"
            className="table-foot bin-foot"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
          >
            <div className="row gap-1.5 bin-sync">
              {error ? (
                <>
                  <Info size={14} />
                  请刷新后重试
                </>
              ) : bin.pending ? (
                <>
                  <RefreshCw size={14} className="spin" />
                  正在同步…
                </>
              ) : bin.excluded ? (
                <>
                  <Info size={14} />有 {bin.excluded} 项无法核验，请在系统回收站核对
                </>
              ) : hidden > 0 ? (
                <>
                  <Info size={14} />
                  全量操作包含筛选外的 {hidden} 项
                </>
              ) : (
                <>
                  <CheckCheck size={15} />与 Windows 回收站同步
                </>
              )}
            </div>
            <div className="row gap-2 bin-all">
              <Button
                variant="outline"
                size="sm"
                className="bin-remove"
                disabled={!bin.all.length || disabled}
                onClick={() => act(bin.all, 'delete', true)}
              >
                <Trash2 />
                清空回收站
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={!bin.all.length || disabled}
                onClick={() => act(bin.all, 'restore', true)}
              >
                <RotateCcw />
                全部恢复
              </Button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
      {detail && (
        <Modal
          title="回收站项目"
          close={() => show(undefined)}
          footer={
            <Button variant="outline" onClick={() => copyText(original(detail))}>
              <Copy />
              复制原路径
            </Button>
          }
        >
          <div className="bin-detail">
            <div className="row gap-3">
              <FileMark item={detail} />
              <strong>
                <bdi>{detail.name}</bdi>
              </strong>
            </div>
            <dl>
              <dt>原位置</dt>
              <dd>
                <bdi>{detail.from}</bdi>
              </dd>
              <dt>类型</dt>
              <dd>{detail.folder ? '文件夹' : '文件'}</dd>
              <dt>大小</dt>
              <dd>{sizeOf(detail)}</dd>
              <dt>删除时间</dt>
              <dd>{dateTime(detail.deleted, true)}</dd>
            </dl>
            {detail.blocked && <Note tone="warn">无法核实该项目的文件身份，请在系统回收站中处理。</Note>}
          </div>
        </Modal>
      )}
      {summary && (
        <Modal
          title={summary.label + (summary.result.stopped ? '已停止' : '结果')}
          close={() => report(undefined)}
          subtitle={'已完成 ' + summary.result.succeeded.length + ' 项，共 ' + summary.list.length + ' 项'}
          footer={<Button onClick={() => report(undefined)}>知道了</Button>}
        >
          {summary.result.interruption ? (
            <Note tone="warn">
              操作中断，后续批次没有执行。请刷新核对当前批次。{summary.result.interruption}
            </Note>
          ) : (
            summary.result.stopped && <Note>已处理的项目保持现状，未开始的项目没有变动。</Note>
          )}
          {summary.result.issues.length > 0 && (
            <BinReview entries={summary.list} issues={summary.result.issues} />
          )}
        </Modal>
      )}
    </>
  )
}

type SortKey = keyof typeof columns
function SortButton({
  id,
  sort,
  order,
}: {
  id: SortKey
  sort: { key: SortKey; desc: boolean }
  order: (id: SortKey) => void
}) {
  const Icon = sort.key !== id ? ArrowUpDown : sort.desc ? ArrowDown : ArrowUp
  return (
    <button
      onClick={() => order(id)}
      className={sort.key === id ? 'sorted' : ''}
      aria-label={'按' + columns[id] + '排序'}
    >
      {columns[id]}
      <Icon />
    </button>
  )
}
