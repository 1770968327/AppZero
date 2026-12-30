import { useState, useRef, useMemo, useLayoutEffect, type ReactNode } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  Activity,
  CornerLeftUp,
  FolderTree,
  AlertCircle,
  ArchiveRestore,
  ArrowRight,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Clock,
  Database,
  File,
  Folder,
  Info,
  LoaderCircle,
  PackageMinus,
  Pause,
  Play,
  ScanSearch,
  ShieldCheck,
  ShieldPlus,
  Sparkles,
  Square,
} from 'lucide-react'
import { call, cancel, jobId } from '@/lib/api'
import { useMotionEnabled } from '@/lib/appearance'
import { ImpactButton } from './Connections'
import { impacts } from '@/lib/evidence'
import { useProcesses, ProcessDialog, Evidence } from './Review'
import {
  bytes,
  cleanText,
  cn,
  itemLabels,
  leaf,
  matches,
  sum,
  selectMainItems,
  toggleItem,
} from '@/lib/utils'
import {
  ask,
  resolveAsk,
  bump,
  copyText,
  fail,
  get,
  go,
  plan,
  refresh,
  restorePoint,
  run,
  safe,
  set,
  showOutcome,
  toast,
  useAZ,
} from '@/lib/state'
import {
  Button,
  Checkbox,
  easing,
  Empty,
  Export,
  Glyph,
  IconButton,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
} from './common'
import type { Item, Outcome, Plan, ResultSet } from '@/lib/types'
import './inspection.css'

const modes = {
  orphan: '孤立缓存预演',
  reset: '重置设置预演',
  normal: '卸载预演',
  force: '强制移除预演',
  entry: '移除失效登记',
  analyse: '占用与影响分析',
  cache: '缓存清理预演',
  remains: '卸载后残留',
}
const reviewPageSize = 100
// Render only a page of the review copy. The confirmed operation always uses the full selection.
function ReviewList<T extends { id: string }>({
  items,
  label,
  render,
}: {
  items: T[]
  label: string
  render: (item: T, index: number) => ReactNode
}) {
  const [page, turn] = useState(0)
  const limit = reviewPageSize
  const start = page * limit
  const pages = Math.ceil(items.length / limit)
  return (
    <div className="plan-review-list">
      {pages > 1 && (
        <div className="bar num">
          <span className="sr-only" role="status">
            第 {page + 1} 页，共 {pages} 页。此处仅分页显示，操作范围包括全部页面。
          </span>
          <button type="button" className="inline-link" disabled={!page} onClick={() => turn(page - 1)}>
            上一页
          </button>
          <select
            aria-label="选择核对范围"
            value={page}
            onChange={(event) => turn(Number(event.target.value))}
          >
            {Array.from({ length: pages }, (_, n) => (
              <option value={n} key={n}>
                {n * limit + 1}–{Math.min((n + 1) * limit, items.length)} / {items.length} 项
              </option>
            ))}
          </select>
          <button
            type="button"
            className="inline-link"
            disabled={page >= pages - 1}
            onClick={() => turn(page + 1)}
          >
            下一页
          </button>
        </div>
      )}
      <div className="confirm-list break" key={page} role="region" aria-label={label} tabIndex={0}>
        {items.slice(start, start + limit).map((item, index) => (
          <div key={item.id}>{render(item, start + index)}</div>
        ))}
      </div>
    </div>
  )
}

function PlanRow({
  item: i,
  index,
  copy,
  chosen,
  select,
  details,
  open,
}: {
  open: () => void
  item: Item
  index: number
  copy: boolean
  chosen: boolean
  select: () => void
  details: () => void
}) {
  const pickable = copy ? i.canCopy : !i.blocked
  const title = i.kind === 'entry' ? i.appName : leaf(i.path)
  const Icon = i.registry ? Database : i.directory ? Folder : File
  return (
    <div data-plan-index={index} className={cn('plan-item', chosen && 'checked', !pickable && 'restricted')}>
      <Checkbox
        checked={chosen}
        disabled={!pickable}
        onCheckedChange={select}
        aria-label={'选择 ' + i.path}
      />
      <button
        className="text-left grow min-w-0"
        onClick={pickable ? select : () => copyText(i.path)}
        aria-pressed={pickable ? chosen : undefined}
        aria-label={pickable ? undefined : '复制路径 ' + i.path}
        title={
          i.path + '\n' + i.reason + (i.blocked ? '\n' + i.blocked : '') + (!pickable ? '\n单击复制路径' : '')
        }
      >
        <div className="row gap-2">
          <Icon size={15} />
          <strong className="ellipsis">{title}</strong>
          <Pill>{i.kind === 'install' && !i.directory ? '程序文件' : itemLabels[i.kind] || i.kind}</Pill>
          {i.nested && <Pill>子项</Pill>}
          {i.blocked && <Pill tone="warn">已保护</Pill>}
        </div>
        <div className="plan-path ellipsis">{i.path}</div>
        <p className={cn('ellipsis', i.blocked && 'warn-text')}>{i.blocked || i.reason}</p>
      </button>
      <div className="item-size">
        <b>{i.registry ? i.files + ' 项' : bytes(i.bytes)}</b>
        <span>{i.registry ? '注册表' : i.files + ' 个文件'}</span>
      </div>
      {i.browsable && (
        <IconButton
          label={'展开' + (itemLabels[i.kind] || '目录') + ' ' + title}
          className="brand-text"
          onClick={open}
        >
          <FolderTree size={16} />
        </IconButton>
      )}
      <IconButton label={'查看关联依据 ' + title} aria-haspopup="dialog" onClick={details}>
        <Info size={16} />
      </IconButton>
    </div>
  )
}

function Queue({
  data,
  done,
  working,
  paused,
  pause,
  stop,
  stopping,
  progress,
  detach,
}: {
  progress: string
  detach: () => void
  data: Plan
  done: Outcome[]
  working: boolean
  paused: boolean
  pause: () => void
  stop: () => void
  stopping: boolean
}) {
  const n = data.apps.length
  const animate = useMotionEnabled()
  return (
    <Modal
      title={n === 1 ? '正在卸载' : '卸载队列'}
      close={() => {}}
      staticView
      className="queue-modal"
      footer={
        <>
          {n > 1 && (
            <Button variant="ghost" disabled={stopping || done.length >= n} onClick={stop}>
              <Square />
              停止后续
            </Button>
          )}
          {paused ? (
            <Button onClick={pause}>
              <Play />
              继续下一项
            </Button>
          ) : (
            <Button variant="outline" disabled={stopping || n === 1 || done.length >= n - 1} onClick={pause}>
              <Pause />
              当前项完成后暂停
            </Button>
          )}
        </>
      }
    >
      <div className="bar" role="status">
        <span className="break">
          {paused
            ? '队列已暂停'
            : stopping
              ? '完成当前项后停止'
              : working
                ? progress || '等待原厂卸载程序完成'
                : '核对卸载结果'}
        </span>
        <b className="num shrink-0">
          {done.length} / {n}
        </b>
      </div>
      <div
        className="progress-rail"
        role="progressbar"
        aria-label="已核对软件"
        aria-valuenow={done.length}
        aria-valuemin={0}
        aria-valuemax={n}
      >
        <motion.div
          initial={false}
          style={{ width: '100%', originX: 0 }}
          animate={{ scaleX: done.length / n }}
          transition={{ duration: animate ? 0.2 : 0, ease: easing }}
        />
      </div>
      <div className="bar mt-3 mb-3">
        <p className="text-xs muted">如需取消卸载，请在原厂卸载窗口中操作。</p>
        {progress && working && !paused && (
          <button className="inline-link" onClick={detach}>
            停止等待
          </button>
        )}
      </div>
      {data.apps.map((a, i) => (
        <div
          key={a.id}
          className="queue-item"
          aria-current={i === done.length && !paused ? 'step' : undefined}
        >
          <Glyph app={a} size={28} />
          <div className="min-w-0 grow">
            <strong className="ellipsis">{a.name}</strong>
            <p className="muted break">
              {done[i]?.message || (i === done.length && !paused ? '正在处理' : '等待中')}
            </p>
          </div>
          {done[i] ? (
            done[i].ok ? (
              <CheckCircle2 className="good-text" size={18} />
            ) : (
              <AlertCircle size={18} className="warn-text" />
            )
          ) : i === done.length && !paused ? (
            <LoaderCircle size={18} className="spin brand-text" />
          ) : (
            <Clock size={17} />
          )}
        </div>
      ))}
    </Modal>
  )
}

function Preview({ data: p }: { data: Plan }) {
  const animate = useMotionEnabled()
  const normal = p.mode === 'normal',
    analyse = p.mode === 'analyse',
    copy = normal || analyse
  const [selected, choose] = useState<string[]>([]),
    [view, change] = useState<'all' | 'ready' | 'protected' | 'selected'>('all'),
    [query, setQuery] = useState('')
  const [trail, walk] = useState<string[]>([])
  const at = trail[trail.length - 1]
  const tabs = useRef<HTMLDivElement>(null)
  const lastFolder = useRef(at)
  useLayoutEffect(() => {
    if (lastFolder.current === at) return
    lastFolder.current = at
    const back = tabs.current?.closest('.modal-body')?.querySelector<HTMLButtonElement>('.folder-bar button')
    const target = back || tabs.current?.querySelector<HTMLButtonElement>('button[aria-pressed="true"]')
    target?.focus({ preventScroll: true })
    target?.scrollIntoView({ block: 'nearest' })
  }, [at])
  const byId = useMemo(() => new Map(p.items.map((i) => [i.id, i])), [p.items])
  const currentFolder = byId.get(at)
  const currentItems = at
    ? (p.folders[at] || []).flatMap((id) => (byId.has(id) ? [byId.get(id)!] : []))
    : p.items
  const enter = async (i: Item) => {
    const updated = p.folders[i.id]
      ? p
      : await run<Plan>('重新核对子项归属', { op: 'children', id: p.id, extra: i.id })
    if (updated) {
      set({ plan: updated })
      walk([...trail, i.id])
      change('all')
      setQuery('')
    }
  }
  const leave = () => {
    walk(trail.slice(0, -1))
    change('all')
    setQuery('')
  }
  const [full, setFull] = useState(false)
  const [group, chooseGroup] = useState<string[] | null>(null)
  const eligible = p.related.filter((v) =>
    p.mode === 'normal' ? !v.issue && v.kind !== 'portable' : p.mode === 'force' ? v.kind !== 'store' : true,
  )
  const [processes, review] = useState(false),
    [item, evidence] = useState<Item>()
  const { status, update } = useProcesses(p)
  const [queue, showQueue] = useState(false),
    [done, completed] = useState<Outcome[]>([]),
    [paused, setPaused] = useState(false),
    [stopping, setStopping] = useState(false)
  const pauseRef = useRef(false),
    stopRef = useRef(false)
  const [progress, setProgress] = useState(''),
    pending = useRef('')
  const detach = async () => {
    const token = pending.current
    if (
      token &&
      (await ask(
        '停止等待当前卸载？',
        '卸载器和子进程将继续运行。轻卸会暂停后续队列，跳过当前软件清理。请稍后刷新核对。',
        '停止等待',
      )) &&
      token === pending.current
    ) {
      await cancel(token).catch(fail)
    }
  }
  const [ai, answer] = useState(''),
    [thinking, wait] = useState(false)
  const settings = useAZ((s) => s.settings)
  const n = p.apps.length,
    a = p.apps[0]
  const filter = (i: Item) => (copy ? i.canCopy : !i.blocked)
  const selectedSet = useMemo(() => new Set(selected), [selected])
  const selectedItems = useMemo(() => p.items.filter((i) => selectedSet.has(i.id)), [p.items, selectedSet])
  const term = query.trim().toLowerCase()
  const filtered = currentItems.filter(
    (i) =>
      (view === 'all' ||
        (view === 'ready' ? filter(i) : view === 'selected' ? selectedSet.has(i.id) : !!i.blocked)) &&
      (!term ||
        [i.path, i.appName, i.reason, i.blocked, itemLabels[i.kind]].join(' ').toLowerCase().includes(term)),
  )
  const hiddenCount =
    selected.length && (at || term || view !== 'all')
      ? selected.length - filtered.filter((i) => selectedSet.has(i.id)).length
      : 0
  const nextFocus = useRef<{ index: number; checkbox: boolean } | null>(null)
  useLayoutEffect(() => {
    const target = nextFocus.current
    if (!target) return
    nextFocus.current = null
    const index = Math.min(target.index, filtered.length - 1)
    const row = tabs.current?.closest('.modal-body')?.querySelector(`[data-plan-index="${index}"]`)
    const control =
      row?.querySelector<HTMLButtonElement>(target.checkbox ? '[role=checkbox]' : 'button.grow') ??
      tabs.current?.querySelector<HTMLButtonElement>('button[aria-pressed=true]')
    control?.focus({ preventScroll: true })
    control?.scrollIntoView({ block: 'nearest' })
  }, [selected, filtered.length, view, term])
  const toggle = (i: Item, index: number) => {
    if (view === 'selected') {
      nextFocus.current = { index, checkbox: !!document.activeElement?.matches('[role=checkbox]') }
    }
    choose((s) => toggleItem(s, i, p))
  }
  const revealSelected = () => {
    nextFocus.current = { index: 0, checkbox: true }
    if (at) walk([])
    setQuery('')
    change('selected')
  }
  const fileBytes = sum(p.items, (i) => i.accounted)
  const selectedBytes = sum(selectedItems, (i) => i.bytes)
  const protectedCount = p.items.filter((i) => !!i.blocked).length
  const ready = currentItems.filter(filter)
  const mainItems = at ? [] : filtered.filter((i) => filter(i) && (!i.nested || i.kind === 'portable'))
  const close = () => set({ plan: undefined })
  const modesAvailable = n === 1 && !a.blocked
  const canLaunch = p.apps.every((e) => !e.blocked && !e.issue && e.kind !== 'portable')
  const runAI = async () => {
    if (!settings.ai || !settings.model) {
      if (
        await ask('使用本机模型', '需要在偏好设置中开启本地 AI，并填写本机已有的 Ollama 模型名。', '去设置')
      )
        go('settings')
      return
    }
    wait(true)
    const text = await safe<string>({ op: 'explain', id: p.id, name: settings.model })
    if (text) answer(text)
    wait(false)
  }
  const act = async () => {
    const count = selected.length
    if (!count && !normal) return
    if (normal) {
      if (!canLaunch) return
      const risks = impacts(p, new Set(p.apps.map((a) => a.id)))
      const ok = await ask(
        '确认卸载 ' + (n === 1 ? a.name : n + ' 款软件') + '？',
        <>
          <p>
            {count ? `将先备份 ${count} 项。备份失败时停止卸载。` : '未选择预先备份。'}原厂卸载器或 Windows
            可能自行删除文件，轻卸只能恢复已备份的内容。
          </p>
          {!!risks.length && (
            <p className="warn-text break">
              涉及 {risks.length} 处关联，含{' '}
              {risks
                .slice(0, 3)
                .map((r) => r.name)
                .join('、')}
              。请先核对影响与备份。
            </p>
          )}
          {!!status?.processes.length && (
            <p className="warn-text">
              发现 {status.processes.length} 个可能关联的进程，请先保存工作并关闭应用。
            </p>
          )}
          <ReviewList
            items={p.apps}
            label="卸载程序与命令"
            render={(v, i) => (
              <>
                <b>{v.name}</b>
                <br />
                {p.commands[i]}
              </>
            )}
          />
          <p>请确认卸载程序来源可信。结束后将重新检查登记和磁盘，残留需另行确认。</p>
        </>,
        '继续卸载',
        true,
      )
      if (!ok) return
    } else {
      const ok = await ask(
        copy ? '备份所选内容？' : p.mode === 'entry' ? '仅移除这些登记？' : '移入恢复中心？',
        <>
          <p>
            {copy
              ? '保留原始内容，并生成可独立校验的备份。'
              : p.mode === 'entry'
                ? '仅处理所选软件登记，磁盘文件保持不变。'
                : '所选内容会从原位置移走，相关软件可能无法继续使用。同盘隔离暂不释放空间。'}
          </p>
          <p>
            {count > reviewPageSize ? '确认后将处理全部 ' : '共 '}
            {count} 项 · {bytes(selectedBytes)}
            {p.mode === 'force' ? '。强制移除将跳过原厂卸载程序。' : ''}
          </p>
          <ReviewList items={selectedItems} label="所选项目路径" render={(i) => i.path} />
        </>,
        copy ? '创建备份' : '确认隔离',
        !copy,
      )
      if (!ok) return
    }
    if (count) {
      const result = await run<Outcome[]>(copy ? '生成备份' : '隔离残留', {
        op: 'apply',
        id: p.id,
        ids: selected,
        mode: copy ? 'backup' : 'isolate',
      })
      if (!result) return
      const stopped = result.length < count
      // This entry describes the cache folders from this scan. Keep it only while
      // the user still has a folder to review, including skips and partial runs.
      if (!copy && p.mode === 'orphan' && !stopped && result.every((o) => o.ok)) {
        const completed = new Set(result.map((o) => o.target))
        const cleared = new Set(
          p.apps
            .filter((app) => p.items.filter((i) => i.appId === app.id).every((i) => completed.has(i.id)))
            .map((app) => app.id),
        )
        set((s) =>
          s.scan
            ? { scan: { ...s.scan, orphans: s.scan.orphans.filter((item) => !cleared.has(item.id)) } }
            : {},
        )
      }
      if (!normal || stopped || result.some((o) => !o.ok)) {
        close()
        showOutcome(
          (copy ? '备份' : '隔离') + (stopped ? '已停止' : '结果'),
          result,
          normal
            ? '没有启动原厂卸载器。'
            : copy
              ? '原始数据保持不变。'
              : '隔离内容继续占用空间。确认无需还原后，可到恢复中心永久清除。',
          'vault',
        )
        if (!copy) refresh()
        return
      }
    }
    if (!normal) return
    set({ queueRunning: true })
    showQueue(true)
    const log: Outcome[] = []
    try {
      for (const app of p.apps) {
        if (stopRef.current) break
        while (pauseRef.current && !stopRef.current) {
          setPaused(true)
          await new Promise((r) => window.setTimeout(r, 140))
        }
        setPaused(false)
        if (stopRef.current) break
        let outcome: Outcome
        const token = jobId()
        pending.current = token
        setProgress('')
        try {
          outcome = await call<Outcome>(
            { op: 'uninstall', id: p.id, extra: app.id },
            (v) => {
              if (pending.current === token && app.kind === 'desktop')
                setProgress(v.stage + (v.detail ? ' · ' + v.detail : ''))
            },
            token,
          )
        } catch (e) {
          outcome = {
            ok: false,
            name: app.name,
            target: app.id,
            record: '',
            bytes: 0,
            denied: false,
            message: cleanText(e),
          }
        }
        pending.current = ''
        setProgress('')
        if (get().confirm) {
          resolveAsk(false)
        }
        log.push(outcome)
        completed([...log])
        if (!outcome.ok && log.length < n) pauseRef.current = true
      }
    } finally {
      set({ queueRunning: false })
      showQueue(false)
    }
    close()
    const ids = log.filter((o) => o.ok).map((o) => o.target)
    await refresh()
    const report: ResultSet = {
      title: log.length < n ? '卸载队列已停止' : '卸载结果',
      items: log,
      remains: ids,
      message: ids.length ? '已核对软件登记，未自动清理任何残留。' : '未验证卸载成功，已跳过清理。',
    }
    if (ids.length) {
      const rest = await run<Plan>('正在复查残留', { op: 'plan', mode: 'remains', ids })
      if (rest) {
        report.message = `已复查 ${ids.length} 款软件，发现 ${rest.items.length} 个关联项，含保护项和子项。${rest.skipped ? '部分位置未完整读取。' : ''}`
        if (rest.items.length) report.retry = () => set({ plan: rest, results: undefined })
        else report.remains = []
      }
    }
    set({ results: report })
  }
  if (queue)
    return (
      <Queue
        progress={progress}
        detach={detach}
        data={p}
        working={done.length < n}
        done={done}
        paused={paused}
        stopping={stopping}
        pause={() => {
          pauseRef.current = !pauseRef.current
          if (!pauseRef.current) setPaused(false)
          else toast('完成当前项后暂停')
        }}
        stop={() => {
          stopRef.current = true
          setStopping(true)
        }}
      />
    )
  return (
    <Modal
      title={
        <>
          {modes[p.mode]}
          <Pill tone="brand">{n} 款</Pill>
        </>
      }
      close={close}
      wide
      className="plan-modal"
      footer={
        <>
          <div className="grow min-w-0 plan-total" role="status">
            <strong className={cn('num', selected.length && 'brand-text')}>
              {copy ? '备份' : '隔离'} {selected.length} 项 · {bytes(selectedBytes)}
            </strong>
            <p className="muted text-xs mt-1">
              {copy ? '复制并校验，不影响原文件' : '同盘隔离 · 本次释放 0 B'}
            </p>
          </div>
          {analyse && modesAvailable && canLaunch && (
            <Button variant="outline" onClick={() => plan([a.id], 'normal')}>
              去卸载
              <ArrowRight />
            </Button>
          )}
          {analyse && modesAvailable && a.kind !== 'store' && (
            <Button variant="outline" onClick={() => plan([a.id], 'force')}>
              强制移除
            </Button>
          )}
          <Button variant="ghost" onClick={close}>
            取消
          </Button>
          <Button
            variant={normal || !copy ? 'destructive' : 'default'}
            disabled={normal ? !canLaunch : !selected.length}
            onClick={act}
          >
            {normal ? (
              <>
                <PackageMinus />
                {selected.length ? '备份并卸载' : '开始卸载'}
              </>
            ) : copy ? (
              <>
                <ShieldPlus />
                备份所选
              </>
            ) : (
              <>
                <ArchiveRestore />
                隔离所选
              </>
            )}
          </Button>
        </>
      }
    >
      <div className="plan-intro">
        <div className="avatar-stack">
          {p.apps.slice(0, 3).map((a) => (
            <Glyph key={a.id} app={a} size={40} />
          ))}
        </div>
        <div className="grow min-w-0">
          <div className="row gap-2">
            <strong className="ellipsis">
              {a.name}
              {n > 1 ? ' 等 ' + n + ' 款' : ''}
            </strong>
            {n > 1 && (
              <button className="inline-link" aria-expanded={full} onClick={() => setFull(!full)}>
                清单{full ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
              </button>
            )}
          </div>
          <p className="muted mt-1 text-xs">
            关联占用 {bytes(fileBytes)} · {p.items.length} 项 · 已保护 {protectedCount} 项
          </p>
        </div>
        <Button
          variant="ghost"
          size="sm"
          className={status?.processes.length ? 'warn-text' : ''}
          onClick={() => review(true)}
          aria-haspopup="dialog"
        >
          <Activity />
          占用进程{status ? ' ' + status.processes.length : ''}
        </Button>
        {!analyse && (
          <IconButton label="创建 Windows 系统还原点" onClick={restorePoint}>
            <ShieldPlus size={17} />
          </IconButton>
        )}
        {n === 1 && (
          <IconButton label="本机 AI 解释" onClick={runAI} disabled={thinking}>
            {thinking ? <LoaderCircle className="spin" size={17} /> : <Sparkles size={17} />}
          </IconButton>
        )}
        <Export type="plan" id={p.id} small />
      </div>
      <ImpactButton data={p} />
      {full && (
        <ReviewList
          items={p.apps}
          label="预演软件清单"
          render={(app) => app.name + (app.version ? ' · ' + app.version : '')}
        />
      )}
      {ai && (
        <div className="ai-answer break" tabIndex={0} role="region" aria-label="本机模型说明">
          <strong>本机模型说明 · 仅供参考</strong>
          <p>{ai}</p>
        </div>
      )}
      {currentFolder ? (
        <motion.div
          className="folder-bar row gap-3"
          key={at}
          initial={animate ? { opacity: 0.5, x: 8 } : false}
          animate={{ opacity: 1, x: 0 }}
          transition={{ duration: animate ? 0.17 : 0, ease: easing }}
        >
          <Button size="sm" variant="outline" onClick={leave}>
            <CornerLeftUp />
            返回上级
          </Button>
          <div className="grow min-w-0">
            <strong className="block ellipsis data-type" title={currentFolder.path}>
              {currentFolder.path}
            </strong>
            <p>可单独勾选子项。选择父项时会取消子项。</p>
          </div>
        </motion.div>
      ) : (
        <Note tone={!copy ? 'warn' : ''}>
          {normal
            ? '可先勾选要备份的内容。原厂卸载器可能改动其他文件，卸载后会再次扫描。'
            : p.mode === 'entry'
              ? '仅处理失效登记，不删除安装文件。'
              : p.mode === 'force'
                ? '跳过原厂卸载器，只隔离勾选项。部分组件仍需通过系统设置处理。'
                : p.mode === 'remains'
                  ? '仅显示卸载后仍然存在的项目。子项和所在目录不能重复选择。'
                  : p.mode === 'orphan'
                    ? '只隔离选中的缓存目录，保留设置、原始文件和注册表。清单中找不到的应用仍可能在使用，请仔细核对。'
                    : p.mode === 'reset'
                      ? '退出软件后按类别勾选。先校验整批备份再重置，试用后可在恢复中心选择“保留新设置并恢复旧版”。'
                      : p.mode === 'cache'
                        ? '请检查缓存和日志，部分软件会在下次启动时重新下载数据。'
                        : '占用为本机文件分配空间。可在重装或重置前备份所选内容。子项不重复计入总量。'}
        </Note>
      )}
      {p.warnings.length > 0 && (
        <div
          className="text-xs warn-text mt-2 plan-warnings break"
          tabIndex={0}
          role="region"
          aria-label="预演提醒"
        >
          {p.warnings.join(' · ')}
        </div>
      )}
      {p.related.length > 0 && ['normal', 'force', 'analyse'].includes(p.mode) && (
        <button className="inline-link mt-1" onClick={() => chooseGroup([])}>
          同一次跟踪中还有 {p.related.length} 款软件未纳入预演
          <ChevronRight size={14} />
        </button>
      )}
      <div className="bar plan-tabs" ref={tabs} tabIndex={-1} role="group" aria-label="筛选预演项目">
        <Tabs
          mini
          value={view}
          change={change}
          options={[
            ['all', '全部', currentItems.length],
            ['ready', copy ? '可备份' : '可隔离', ready.length],
            ['protected', '受保护', currentItems.filter((i) => i.blocked).length],
            ...(!at ? [['selected', '已选', selectedItems.length] as const] : []),
          ]}
        />
        <SearchField value={query} onChange={setQuery} placeholder="筛选路径和类型" />
      </div>
      {filtered.length ? (
        <div className="plan-items">
          <VirtualList
            items={filtered}
            itemKey={(i) => i.id}
            height={82}
            reset={query + view + at}
            render={(i, index) => (
              <PlanRow
                item={i}
                index={index}
                open={() => enter(i)}
                details={() => evidence(i)}
                chosen={selectedSet.has(i.id)}
                select={() => toggle(i, index)}
                copy={copy}
              />
            )}
          />
        </div>
      ) : (
        <Empty
          title={
            at && !currentItems.length
              ? '目录为空'
              : view === 'selected' && !selected.length
                ? '还没有勾选项目'
                : p.items.length
                  ? '没有匹配的项目'
                  : '未找到可列出的关联项'
          }
          hint={
            term || view !== 'all'
              ? '清除筛选即可返回当前范围的全部项目。'
              : at
                ? '返回上级目录选择其他项目。'
                : normal
                  ? '仍可使用原厂卸载程序。'
                  : p.skipped
                    ? '部分位置未能访问。'
                    : '当前扫描范围内没有更多结果。'
          }
        >
          {(term || view !== 'all') && (
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                setQuery('')
                change('all')
                tabs.current?.querySelector<HTMLButtonElement>('button')?.focus()
              }}
            >
              清除筛选
            </Button>
          )}
        </Empty>
      )}
      <div className="row gap-4 plan-actions">
        {!at && view !== 'selected' && (
          <button
            className="inline-link"
            title="用当前列表中的可选主项替换原有选择"
            disabled={!mainItems.length}
            onClick={() => choose(selectMainItems(mainItems))}
          >
            选择可{copy ? '备份' : '隔离'}的主项
          </button>
        )}
        <button
          className="inline-link"
          disabled={!selected.length}
          onClick={() => {
            nextFocus.current = { index: -1, checkbox: false }
            choose([])
          }}
        >
          清空
        </button>
        <div className="spacer" />
        {hiddenCount > 0 ? (
          <button className="inline-link warn-text" onClick={revealSelected}>
            当前列表之外已选 {hiddenCount} 项 · 查看
          </button>
        ) : (
          <small className="muted">{selected.length ? '执行前需再次确认' : '默认不勾选任何项目'}</small>
        )}
      </div>
      <AnimatePresence>
        {group && (
          <Modal
            title="同一次跟踪的软件"
            key="group"
            close={() => chooseGroup(null)}
            footer={
              <>
                <Button variant="ghost" onClick={() => chooseGroup(null)}>
                  返回
                </Button>
                <Button
                  disabled={!group.length}
                  onClick={() => plan([...p.apps.map((v) => v.id), ...group], p.mode)}
                >
                  加入并重新预演
                </Button>
              </>
            }
          >
            <Note>同期变化可能来自其他程序。请核对后逐项选择，重新预演会清空已勾选的文件。</Note>
            {p.related.map((v) => (
              <label className="row gap-3 mt-4" key={v.id}>
                <Checkbox
                  aria-label={'加入 ' + v.name}
                  checked={group.includes(v.id)}
                  disabled={!eligible.includes(v)}
                  onCheckedChange={() =>
                    chooseGroup(group.includes(v.id) ? group.filter((id) => id !== v.id) : [...group, v.id])
                  }
                />
                <Glyph app={v} size={28} />
                <div className="grow min-w-0">
                  <strong className="ellipsis">{v.name}</strong>
                  <p className="muted text-xs">
                    {eligible.includes(v) ? v.publisher || v.version : '不适用当前操作'}
                  </p>
                </div>
              </label>
            ))}
          </Modal>
        )}
        {processes && (
          <ProcessDialog key="processes" p={p} status={status} update={update} close={() => review(false)} />
        )}
        {item && <Evidence key={item.id} item={item} close={() => evidence(undefined)} />}
      </AnimatePresence>
    </Modal>
  )
}

function Results({ data }: { data: ResultSet }) {
  const close = () => set({ results: undefined })
  const ok = useMemo(() => data.items.filter((i) => i.ok).length, [data.items])
  const bad = data.items.length - ok
  const [query, search] = useState('')
  const [issues, filterIssues] = useState(false)
  const [page, turn] = useState(0)
  const batch = data.items.length > 8 || (bad > 0 && ok > 0)
  const rows = useMemo(() => {
    if (!batch || (!query && !(issues && bad))) return data.items
    return data.items.filter((i) => (!issues || !bad || !i.ok) && matches(query, i.name, i.message))
  }, [data.items, batch, query, issues, bad])
  const pages = Math.max(1, Math.ceil(rows.length / 40))
  const current = Math.min(page, pages - 1)
  const ticket = data.items.find((i) => i.ticket)?.ticket
  const retryId = data.items.find((i) => !!i.retry)?.retry
  const [notice, notify] = useState(false)
  const defer = async () => {
    if (!retryId) return
    if (
      !(await ask(
        '加入待复查？',
        notice
          ? '将在下次登录时通过 Windows RunOnce 打开轻卸，请保留程序位置。届时需重新确认，文件不会自动删除。'
          : '在恢复中心保存占用记录，稍后手动复查，不添加开机启动项。',
        '加入待复查',
      ))
    )
      return
    const r = await run<null>('保存复查记录', { op: 'defer', id: retryId, flag: notice }, false)
    if (r !== undefined) {
      bump()
      go('vault')
      toast('已加入待复查')
    }
  }
  const retry = async () => {
    if (
      !ticket ||
      !(await ask(
        '仅重试需要管理员权限的项目？',
        '轻卸将通过 Windows 请求一次授权，重新读取登记和文件状态。请在系统窗口中逐项核对，已完成的内容不会重复处理。',
        '请求授权',
      ))
    )
      return
    const result = await run<Outcome[]>('等待管理员授权', { op: 'elevated', id: ticket }, false)
    if (!result) {
      set({ results: { ...data, items: data.items.map((i) => ({ ...i, ticket: '' })) } })
      return
    }
    showOutcome('授权操作结果', result, '只显示本次重试。其他未处理的项目请刷新后重新预演。', data.target)
    await refresh()
  }
  return (
    <Modal
      className="outcome-view"
      title={
        <>
          {bad ? (
            <AlertCircle className="warn-text" />
          ) : ok ? (
            <CheckCircle2 className="good-text" />
          ) : (
            <Info className="brand-text" />
          )}
          {data.title}
        </>
      }
      close={close}
      footer={
        <>
          <div className="grow text-sm num outcome-total" role="status">
            <span className={ok ? 'good-text' : 'muted'}>完成 {ok} 项</span>
            {bad > 0 && <span className="warn-text">未完成 {bad} 项</span>}
          </div>
          {ticket ? (
            <Button variant="outline" onClick={retry}>
              <ShieldCheck />
              授权重试
            </Button>
          ) : (
            data.target && (
              <Button variant="outline" onClick={() => go(data.target!)}>
                {data.target === 'vault' ? '打开恢复中心' : '查看详情'}
              </Button>
            )
          )}
          {data.remains?.length ? (
            <Button onClick={data.retry || (() => plan(data.remains!, 'remains'))}>
              <ScanSearch />
              复查残留
            </Button>
          ) : (
            <Button onClick={close}>完成</Button>
          )}
        </>
      }
    >
      {data.message && <Note tone={bad ? 'warn' : ok ? 'good' : ''}>{data.message}</Note>}
      {retryId && (
        <div className="delayed">
          <strong>有 {data.items.filter((i) => i.retry).length} 项被占用</strong>
          <p>可在应用退出或重启后再次核对。内容改变的项目将自动跳过。</p>
          <div className="bar mt-2">
            <label className="row gap-2">
              <Checkbox checked={notice} onCheckedChange={(v) => notify(v === true)} />
              下次登录时提醒
            </label>
            <Button variant="outline" size="sm" onClick={defer}>
              加入待复查
            </Button>
          </div>
        </div>
      )}
      {batch && (
        <div className="outcome-tools">
          <SearchField
            placeholder="搜索名称或结果"
            value={query}
            onChange={(v) => {
              search(v)
              turn(0)
            }}
          />
          {!!bad && (
            <label className="row gap-2">
              <Checkbox
                checked={issues}
                onCheckedChange={(v) => {
                  filterIssues(v === true)
                  turn(0)
                }}
              />
              仅未完成
            </label>
          )}
          <span className="num" role="status">
            {rows.length} 项
          </span>
          {pages > 1 && (
            <div className="row gap-2">
              <Button variant="outline" size="sm" disabled={!current} onClick={() => turn(current - 1)}>
                上一页
              </Button>
              <span>
                {current + 1} / {pages}
              </span>
              <Button
                variant="outline"
                size="sm"
                disabled={current + 1 >= pages}
                onClick={() => turn(current + 1)}
              >
                下一页
              </Button>
            </div>
          )}
        </div>
      )}
      <div className="mt-3 outcome-list" key={current}>
        {!data.items.length && <p className="muted">没有可列出的处理记录</p>}
        {batch && !rows.length && <p className="muted">没有匹配的结果</p>}
        {rows.slice(current * 40, (current + 1) * 40).map((i, k) => (
          <div className="queue-item" key={k} data-issue={!i.ok || undefined}>
            <span className="sr-only">{i.ok ? '已完成' : '未完成'}</span>
            {i.ok ? (
              <Check size={16} className="good-text" />
            ) : (
              <AlertCircle size={16} className="warn-text" />
            )}
            <div className="grow min-w-0">
              <strong className="break">{i.name}</strong>
              <p className="break muted">{i.message}</p>
            </div>
            {i.bytes > 0 && <small>{bytes(i.bytes)}</small>}
          </div>
        ))}
      </div>
    </Modal>
  )
}
export function PlanDialogs() {
  const p = useAZ((s) => s.plan),
    result = useAZ((s) => s.results)
  return (
    <AnimatePresence>
      {p && <Preview key={p.origin || p.id} data={p} />}
      {result && <Results key="reports" data={result} />}
    </AnimatePresence>
  )
}
