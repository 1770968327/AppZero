import { useEffect, useMemo, useState } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  CalendarClock,
  Check,
  ChevronDown,
  CircleAlert,
  Copy,
  ExternalLink,
  FolderOpen,
  Info,
  LockKeyhole,
  MoreHorizontal,
  PanelTop,
  Plus,
  Power,
  PowerOff,
  RefreshCw,
  ServerCog,
  Settings2,
  Shield,
  Trash2,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Header,
  IconButton,
  Input,
  Loading,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  Toggle,
  VirtualList,
  spring,
} from '@/components/common'
import { ask, bump, copyText, fail, reveal, run, safe, showOutcome, toast, useAZ } from '@/lib/state'
import { useResource } from '@/lib/useResource'
import { useMotionEnabled } from '@/lib/appearance'
import { pick } from '@/lib/api'
import { cn, leaf, matches, searchTerms } from '@/lib/utils'
import type { ComponentEntry as Row, Outcome } from '@/lib/types'

type Scope = 'run' | 'task' | 'service'
type Change = 'enable' | 'disable' | 'remove'
const actions = { enable: '启用', disable: '禁用', remove: '移除' }
const categories = { run: '启动项', task: '计划任务', service: '服务' }
const sources = { run: '登录时启动', once: '仅下次登录', folder: '启动文件夹', task: '登录计划任务' }
const valid = (r: Row, action: Change) =>
  !r.blocked &&
  (action === 'enable'
    ? !r.enabled && !r.missing
    : action === 'disable'
      ? r.enabled
      : r.category !== 'task' || (r.source.startsWith('\\AppZero - ') && r.publisher === 'AppZero'))

function ComponentStatus({ row }: { row: Row }) {
  const active = row.enabled && (row.category !== 'service' || row.status === '正在运行')
  return (
    <Pill tone={active ? 'good' : ''}>
      <i className="component-state-light" aria-hidden />
      {row.status}
    </Pill>
  )
}

function NewStartup({ close, created }: { close: () => void; created: (s: Scope) => void }) {
  const [name, edit] = useState(''),
    [path, choose] = useState(''),
    [args, params] = useState(''),
    [mode, change] = useState<keyof typeof sources>('run')
  const [common, share] = useState(false)
  const select = async () => {
    try {
      const file = await pick('app')
      if (file) {
        choose(file)
        if (!name) edit(leaf(file).replace(/\.exe$/i, ''))
      }
    } catch (e) {
      fail(e)
    }
  }
  const add = async () => {
    if (
      !(await ask(
        '添加启动项？',
        <>
          <p>
            {common
              ? '将在所有用户范围中添加启动项，Windows 可能请求管理员授权。'
              : '将在当前用户登录后启动以下程序。请确认来源和参数可信。'}
          </p>
          <div className="confirm-list">
            {name} · {sources[mode]}
            <br />
            {path} {args}
          </div>
        </>,
        '确认添加',
      ))
    )
      return
    const r = await run<null>(
      '添加启动项',
      { op: 'startupAdd', mode, name, path, extra: args, flag: common },
      false,
    )
    if (r !== undefined) {
      created(mode === 'task' ? 'task' : 'run')
      bump()
      toast('已添加启动项')
    }
  }
  return (
    <Modal
      title="添加启动项"
      close={close}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            取消
          </Button>
          <Button disabled={!name.trim() || !path.trim()} onClick={add}>
            <Plus />
            添加
          </Button>
        </>
      }
    >
      <div className="form-column startup-form">
        <label>
          应用程序
          <div className="row gap-2">
            <Input value={path} onChange={(e) => choose(e.target.value)} placeholder="本地 EXE 完整路径" />
            <Button variant="outline" onClick={select}>
              <FolderOpen />
              浏览
            </Button>
          </div>
        </label>
        <label>
          名称
          <Input
            value={name}
            maxLength={99}
            onChange={(e) => edit(e.target.value)}
            placeholder="便于识别的名称"
          />
        </label>
        <label>
          启动参数 · 可选
          <Input
            disabled={common}
            value={args}
            onChange={(e) => params(e.target.value)}
            placeholder="仅填写应用支持的参数"
          />
        </label>
        <label>
          启动方式
          <select
            value={mode}
            onChange={(e) => {
              change(e.target.value as keyof typeof sources)
              if (e.target.value === 'task') share(false)
            }}
          >
            {Object.entries(sources).map(([v, title]) => (
              <option key={v} value={v}>
                {title}
              </option>
            ))}
          </select>
        </label>
        {mode !== 'task' && (
          <div className="bar">
            <strong>生效范围</strong>
            <Tabs
              mini
              value={common ? 'common' : 'current'}
              options={[
                ['current', '当前用户'],
                ['common', '所有用户'],
              ]}
              change={(value) => {
                share(value === 'common')
                if (value === 'common') params('')
              }}
            />
          </div>
        )}
        <Note key={common ? 'all' : 'self'} tone={common ? 'warn' : ''}>
          {common
            ? '需要管理员授权，仅支持 Program Files 中有明确安装登记的程序，不允许附加参数。' +
              (mode === 'once' ? '仅在符合条件的管理员登录时生效。' : '')
            : '仅为当前用户添加，不会覆盖同名登记。计划任务采用普通用户权限。'}
        </Note>
      </div>
    </Modal>
  )
}

export default function Startup() {
  const initial = useAZ((s) => s.componentQuery)
  const animated = useMotionEnabled()
  const [tab, select] = useState<Scope>('run'),
    [query, search] = useState(initial),
    [filter, show] = useState('all'),
    [adding, create] = useState(false)
  const [selected, choose] = useState<string[]>([]),
    [detail, open] = useState<Row>()
  const { rows, loading, failed, reload } = useResource<Row>('background', tab)
  const service = tab === 'service',
    task = tab === 'task'
  useEffect(() => {
    search(initial)
  }, [initial])
  useEffect(() => {
    choose([])
    open(undefined)
  }, [query, filter, tab, loading])
  const filters: [string, string][] = [
    ['all', '全部状态'],
    ['enabled', '已启用'],
    ['disabled', '已禁用'],
    ['missing', '目标缺失'],
    ['linked', '已关联软件'],
  ]
  if (task) filters.push(['login', '登录或开机'])
  const { matching, missing, enabled } = useMemo(() => {
    const terms = searchTerms(query)
    const matching = terms.length
      ? rows.filter((r) =>
          matches(terms, r.name, r.command, r.publisher, r.scope, r.linked, r.source, r.status),
        )
      : rows
    let missing = 0,
      enabled = 0
    for (const row of matching) {
      if (row.missing) missing++
      if (row.enabled) enabled++
    }
    return { matching, missing, enabled }
  }, [rows, query])
  const list = useMemo(() => {
    if (filter === 'all') return matching
    return matching.filter((r) => {
      if (filter === 'enabled') return r.enabled
      if (filter === 'disabled') return !r.enabled
      if (filter === 'missing') return r.missing
      if (filter === 'linked') return !!r.linked
      return r.login
    })
  }, [matching, filter])
  const selectedIds = useMemo(() => new Set(selected), [selected])
  const chosen = useMemo(
    () => (selectedIds.size ? list.filter((c) => selectedIds.has(c.id)) : []),
    [list, selectedIds],
  )
  const actionable = useMemo(() => list.filter((c) => !c.blocked), [list])
  const current = filters.find((f) => f[0] === filter)?.[1]
  const switchTab = (scope: Scope) => {
    select(scope)
    show('all')
  }
  const settings = () => safe({ op: 'settings', mode: service ? 'services' : task ? 'tasks' : 'startup' })
  const toggle = (id: string) => choose((s) => (s.includes(id) ? s.filter((v) => v !== id) : [...s, id]))
  const change = async (mode: Change, targets: Row[]) => {
    const validRows = targets.filter((r) => valid(r, mode))
    if (!validRows.length) return
    const text =
      mode === 'enable'
        ? '请确认这些应用适合随系统登录或按原触发条件运行。'
        : task
          ? mode === 'remove'
            ? '仅删除由轻卸创建的任务。此操作无法自动还原。'
            : '将停用所选任务，之后可以在此重新启用。'
          : mode === 'remove'
            ? '移除启动登记，已备份的内容可在恢复中心找回。'
            : '启动登记将备份并停用。需要时可在本页重新启用。'
    if (
      !(await ask(
        actions[mode] + validRows.length + ' 个' + categories[tab] + '？',
        <>
          <p>{text}</p>
          <div className="confirm-list">
            {validRows.map((r) => (
              <p key={r.id}>
                <b>{r.name}</b>
                <br />
                {r.command}
              </p>
            ))}
          </div>
          {validRows.length !== targets.length && (
            <p>另有 {targets.length - validRows.length} 项状态不适用，已跳过。</p>
          )}
        </>,
        '确认' + actions[mode],
        mode === 'remove',
      ))
    )
      return
    open(undefined)
    const result = await run<Outcome[]>('更新' + categories[tab], {
      op: 'startupChange',
      ids: validRows.map((r) => r.id),
      extra: tab,
      mode,
    })
    if (result) {
      choose([])
      showOutcome(
        categories[tab] + actions[mode] + '结果',
        result,
        result.length < validRows.length ? '已停止，未处理其余项目。' : undefined,
        mode === 'remove' && !task ? 'vault' : undefined,
      )
    }
  }
  return (
    <>
      <Header
        title="启动与后台"
        subtitle="管理登录启动项，核对软件关联的任务与服务"
        actions={
          <>
            <IconButton label="刷新组件" onClick={reload} disabled={loading}>
              <RefreshCw size={16} className={loading ? 'spin' : ''} />
            </IconButton>
            <Button variant="outline" onClick={settings}>
              系统管理
              <ExternalLink />
            </Button>
            <Button onClick={() => create(true)}>
              <Plus />
              添加启动项
            </Button>
          </>
        }
      />
      <div className="bar library-bar">
        <SearchField hotkey placeholder="搜索名称、关联软件或命令" value={query} onChange={search} />
        <Menu
          items={filters.map(([v, label]) => ({
            label,
            icon: filter === v ? Check : undefined,
            run: () => show(v),
          }))}
        >
          <Button variant={filter === 'all' ? 'outline' : 'secondary'}>
            <Settings2 />
            {current}
            <ChevronDown />
          </Button>
        </Menu>
      </div>
      <div className="tool-tabs bar">
        <Tabs
          value={tab}
          change={switchTab}
          options={[
            ['run', '启动项'],
            ['task', '计划任务'],
            ['service', '系统服务'],
          ]}
        />
        {!loading && !failed && (
          <div className="startup-overview row text-xs muted num">
            <span>
              {filter === 'all' ? '共 ' + list.length : '显示 ' + list.length + ' / ' + matching.length} 项
            </span>
            <button
              aria-pressed={filter === 'enabled'}
              disabled={!enabled && filter !== 'enabled'}
              onClick={() => show(filter === 'enabled' ? 'all' : 'enabled')}
            >
              <Power size={13} aria-hidden />
              已启用 {enabled}
            </button>
            <button
              data-warning={missing > 0 || undefined}
              aria-pressed={filter === 'missing'}
              disabled={!missing && filter !== 'missing'}
              onClick={() => show(filter === 'missing' ? 'all' : 'missing')}
            >
              <CircleAlert size={13} aria-hidden />
              目标缺失 {missing}
            </button>
          </div>
        )}
      </div>
      {loading ? (
        <Loading text={'正在读取' + categories[tab] + '…'} />
      ) : !list.length ? (
        <Empty
          icon={PanelTop}
          title={failed ? '组件读取失败' : '没有符合条件的' + categories[tab]}
          hint={query ? '可切换其他类别，或清除搜索。' : '尝试刷新或更改筛选条件。'}
        >
          <Button
            variant="outline"
            onClick={() => {
              search('')
              show('all')
              reload()
            }}
          >
            重新读取
          </Button>
        </Empty>
      ) : (
        <>
          <div className="row col-strip">
            {!service && (
              <Checkbox
                aria-label="选择全部可管理项"
                checked={
                  chosen.length && chosen.length === actionable.length
                    ? true
                    : chosen.length
                      ? 'indeterminate'
                      : false
                }
                disabled={!actionable.length}
                onCheckedChange={(v) => choose(v ? actionable.map((c) => c.id) : [])}
              />
            )}
            <span className="grow">名称和启动命令</span>
            <span className="scope-col">来源 / 范围</span>
            <span className="state-col">状态</span>
            <span className="component-end" />
          </div>
          <VirtualList
            items={list}
            itemKey={(c) => c.id}
            height={68}
            reset={tab + query + filter}
            render={(c) => {
              const Icon = service ? ServerCog : task ? CalendarClock : PanelTop
              return (
                <div className={cn('tool-row component-row', selectedIds.has(c.id) && 'is-picked')}>
                  {!service && (
                    <Checkbox
                      disabled={!!c.blocked}
                      checked={selectedIds.has(c.id)}
                      onCheckedChange={() => toggle(c.id)}
                      aria-label={'选择 ' + c.name}
                    />
                  )}
                  <button className="row min-w-0 grow gap-3 text-left" onClick={() => open(c)}>
                    <span className="small-mark" data-missing={c.missing || undefined}>
                      <Icon />
                    </span>
                    <div className="min-w-0 grow">
                      <div className="row gap-2">
                        <strong className="ellipsis">{c.name}</strong>
                        {c.missing && <Pill tone="warn">目标缺失</Pill>}
                      </div>
                      <p className="ellipsis" title={c.command}>
                        {c.linked ? c.linked + ' · ' : ''}
                        {c.command || c.source}
                      </p>
                    </div>
                  </button>
                  <small className="scope-col ellipsis muted" title={c.source}>
                    {c.scope}
                  </small>
                  <div className="state-col">
                    <ComponentStatus row={c} />
                  </div>
                  <div className="row component-end justify-end gap-2">
                    {!service &&
                      (c.blocked ? (
                        <span title={c.blocked} className="muted px-2">
                          <LockKeyhole size={15} />
                        </span>
                      ) : (
                        <Toggle
                          checked={c.enabled}
                          label={(c.enabled ? '禁用 ' : '启用 ') + c.name}
                          disabled={c.missing && !c.enabled}
                          change={(v) => change(v ? 'enable' : 'disable', [c])}
                        />
                      ))}
                    <Menu
                      items={[
                        { label: '查看详情', run: () => open(c), icon: Info },
                        {
                          label: '定位程序',
                          run: () => reveal(c.target, true),
                          icon: FolderOpen,
                          disabled: c.missing || !c.target,
                        },
                        {
                          label: '复制命令',
                          run: () => copyText(c.command),
                          icon: Copy,
                          disabled: !c.command,
                        },
                        ...(service
                          ? []
                          : [
                              {
                                label: '移除' + categories[tab],
                                run: () => change('remove', [c]),
                                icon: Trash2,
                                danger: true,
                                disabled: !valid(c, 'remove'),
                              },
                            ]),
                      ]}
                    >
                      <button className="icon-btn" aria-label={c.name + ' 的操作'}>
                        <MoreHorizontal size={18} />
                      </button>
                    </Menu>
                  </div>
                </div>
              )
            }}
          />
        </>
      )}
      <div className="startup-tail">
        <AnimatePresence initial={false}>
          {!!chosen.length ? (
            <motion.div
              key="actions"
              className="action-line row gap-2"
              initial={animated ? { y: 12, scale: 0.98, opacity: 0 } : false}
              animate={{ y: 0, scale: 1, opacity: 1, pointerEvents: 'auto' }}
              exit={{
                y: 8,
                opacity: 0,
                pointerEvents: 'none',
                transition: { duration: animated ? 0.12 : 0 },
              }}
              transition={animated ? spring : { duration: 0 }}
            >
              <strong className="text-sm">已选 {chosen.length} 项</strong>
              <button
                className="inline-link"
                onClick={(event) => {
                  const page = event.currentTarget.closest('.page')
                  const origin =
                    page?.querySelector<HTMLElement>('.component-row.is-picked [role="checkbox"]') ??
                    page?.querySelector<HTMLElement>('[role="checkbox"]:enabled')
                  origin?.focus({ preventScroll: true })
                  choose([])
                }}
              >
                取消
              </button>
              <div className="spacer" />
              {(['enable', 'disable', 'remove'] as const).map((mode, i) => {
                const Icon = [Power, PowerOff, Trash2][i]
                return (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!chosen.some((c) => valid(c, mode))}
                    onClick={() => change(mode, chosen)}
                    key={mode}
                  >
                    <Icon />
                    {actions[mode]}
                  </Button>
                )
              })}
            </motion.div>
          ) : (
            <div className="footline" key="foot">
              <Shield size={14} />
              {service
                ? '服务仅供检查，可从系统管理中查看控制选项。'
                : task
                  ? '仅可移除由轻卸创建的任务，系统任务受保护。'
                  : '禁用时保留启动登记备份，Windows 已禁用的项目请通过系统设置管理。'}
            </div>
          )}
        </AnimatePresence>
      </div>
      <AnimatePresence>
        {adding && (
          <NewStartup
            key="add"
            close={() => create(false)}
            created={(s) => {
              create(false)
              switchTab(s)
              search('')
            }}
          />
        )}
        {detail && (
          <Modal
            key="more"
            title={detail.name}
            close={() => open(undefined)}
            footer={
              <>
                <Button variant="ghost" disabled={!detail.command} onClick={() => copyText(detail.command)}>
                  复制命令
                </Button>
                {!service && valid(detail, 'remove') && (
                  <Button variant="outline" onClick={() => change('remove', [detail])}>
                    <Trash2 />
                    移除
                  </Button>
                )}
                <Button
                  disabled={detail.missing || !detail.target}
                  onClick={() => reveal(detail.target, true)}
                >
                  <FolderOpen />
                  定位程序
                </Button>
              </>
            }
          >
            <div className="kv-list startup-facts">
              <div>
                <small>状态</small>
                <div className="row gap-2">
                  <ComponentStatus row={detail} />
                  {detail.missing && <Pill tone="warn">目标缺失</Pill>}
                </div>
              </div>
              {[
                ['来源', detail.scope],
                ['登记位置', detail.source],
                ['命令', detail.command],
                ['关联软件', detail.linked],
                ['发布者', detail.publisher],
              ].map(([s, v]) => (
                <div key={s}>
                  <small>{s}</small>
                  <div className="break">{v || '—'}</div>
                </div>
              ))}
            </div>
            {detail.blocked && <Note>{detail.blocked}</Note>}
          </Modal>
        )}
      </AnimatePresence>
    </>
  )
}
