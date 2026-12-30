import { useState, useEffect, useMemo, useDeferredValue } from 'react'
import { AnimatePresence } from 'motion/react'
import {
  FlaskConical,
  Check,
  Eye,
  Trash2,
  Activity,
  ArchiveRestore,
  ChevronDown,
  ChevronRight,
  Copy,
  FolderPlus,
  History,
  Info,
  PackageOpen,
  Play,
  Plus,
  ScanSearch,
  Settings2,
  Square,
  TriangleAlert,
  Undo2,
  X,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Count,
  Empty,
  Export,
  Glyph,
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
} from '@/components/common'
import { SectionHeader } from '@/components/SectionHeader'
import { Proof, ServicePanel, enhancement } from '@/components/TraceService'
import { OrbitArt } from '@/components/artwork'
import {
  ask,
  bump,
  copyText,
  fail,
  openTrace,
  plan,
  run,
  safe,
  set,
  stopMonitor,
  toast,
  useAZ,
} from '@/lib/state'
import { pick } from '@/lib/api'
import { dateTime, duration, leaf, locked, matches, searchTerms } from '@/lib/utils'
import { useResource } from '@/lib/useResource'
import type { Trace } from '@/lib/types'

const phases: Record<string, string> = {
  install: '安装',
  first: '首次运行',
  upgrade: '更新',
  usage: '日常使用',
}
const decisions: Record<string, string> = {
  keep: '已保留软件',
  review: '仅查看变化',
  uninstall: '已转卸载预演',
}
const ops: Record<string, string> = { create: '新增', modify: '修改', remove: '移除', rename: '重命名' }
const kinds: Record<string, string> = { registry: '注册表', value: '键值', file: '文件', process: '进程' }
function elapsed(t: Trace) {
  return duration(t.segments?.reduce((n, s) => n + s.end - s.start, 0) || t.end - t.start)
}
function Changes({ trace: t, live = false }: { trace: Trace; live?: boolean }) {
  const [category, select] = useState<'all' | 'file' | 'registry' | 'process' | 'related' | 'other'>('all'),
    [q, search] = useState('')
  const [segment, period] = useState(-1)
  const range = t.segments?.[segment]
  const query = useDeferredValue(q.trim())
  const appNames = useMemo(() => new Map(t.apps.map((a) => [a.id, a.name])), [t.apps])
  // Keep the original event indices for virtual rows, including when a filter hides some events.
  const rows = useMemo(() => {
    const indices: number[] = []
    const terms = searchTerms(query)
    for (let i = t.changes.length - 1; i >= 0; i--) {
      const e = t.changes[i]
      if (range && (e.time < range.start || e.time > range.end)) continue
      if (
        category !== 'all' &&
        e.kind !== category &&
        !(category === 'registry' && e.kind === 'value') &&
        !(category === 'other' && !e.app) &&
        !(category === 'related' && e.app)
      )
        continue
      if (terms.length && !matches(terms, e.path, ops[e.op] || e.op, appNames.get(e.app) || '')) continue
      indices.push(i)
    }
    return indices
  }, [t.changes, range, category, query, appNames])
  const options: [typeof category, string][] = [
    ['all', '全部'],
    ['file', '文件'],
    ['registry', '注册表'],
    ['process', '进程'],
  ]
  if (!live) options.push(['related', t.trial ? '试用目标' : '已关联'])
  if (!live && t.trial) options.push(['other', '同期其他'])
  return (
    <>
      <div className={t.trial ? 'bar tool-tabs trial-tabs' : 'bar tool-tabs'}>
        <Tabs value={category} change={select} options={options} />
        {t.segments?.length > 1 && (
          <select
            className="segment-picker"
            aria-label="跟踪批次"
            value={segment}
            onChange={(e) => period(Number(e.target.value))}
          >
            <option value={-1}>所有批次</option>
            {t.segments.map((s, i) => (
              <option key={i} value={i}>
                第 {i + 1} 次 · {s.phase ? phases[s.phase] : dateTime(s.start)}
              </option>
            ))}
          </select>
        )}
        <SearchField value={q} onChange={search} placeholder="筛选事件和路径" />
      </div>
      {rows.length ? (
        <VirtualList
          items={rows}
          height={47}
          itemKey={String}
          reset={category + query + segment}
          render={(index) => {
            const e = t.changes[index]
            return (
              <div className="tool-row event-row">
                <small className="muted num">{dateTime(e.time, true).slice(11)}</small>
                <span>{kinds[e.kind]}</span>
                <Pill tone={e.op === 'create' ? 'good' : e.op === 'remove' ? 'warn' : ''}>
                  {ops[e.op] || e.op}
                </Pill>
                <button className="ellipsis text-left grow" title={e.path} onClick={() => copyText(e.path)}>
                  {e.path}
                </button>
                {e.app && <Pill tone="brand">{appNames.get(e.app) || '已关联'}</Pill>}
                <IconButton label="复制路径" onClick={() => copyText(e.path)}>
                  <Copy size={14} />
                </IconButton>
              </div>
            )
          }}
        />
      ) : (
        <Empty
          icon={Activity}
          title={live ? '正在等待新的变动' : '没有符合条件的变动'}
          hint={live ? '请在其他窗口中完成安装。' : '并发事件只有在路径与登记一致时才会关联到软件。'}
        />
      )}
    </>
  )
}

function Coverage({ t }: { t: Trace }) {
  return (
    <>
      <Note>
        结合目录和注册表通知、定期快照及安装前后的软件清单。其他应用的同期变化也可能被记录，短暂变更或未监控目录可能遗漏。
      </Note>
      {!!t.warnings.length && (
        <Note tone="warn" className="mt-2">
          {t.warnings.join(' · ')}
        </Note>
      )}
      {t.installer && (
        <>
          <h4 className="mt-4">安装包</h4>
          <p className="break text-xs mt-1">
            {t.installer} · PID {t.pid}
            {t.exit != null ? ' · 退出代码 ' + t.exit : ''}
          </p>
        </>
      )}
      {t.segments?.length > 0 && (
        <div className="path-list">
          {t.segments.map((s, i) => (
            <p key={i} className="break">
              <b>
                第 {i + 1} 次 · {s.phase ? phases[s.phase] + ' · ' : ''}
                {dateTime(s.start, true)}
              </b>{' '}
              · {s.total} 条 · {duration(s.end - s.start)}
              <br />
              {s.installer || '手动跟踪'}
              {t.trial && i > 0 && s.start > t.segments[i - 1].end && (
                <span className="warn-text">
                  {' '}
                  · 与上段之间有 {duration(s.start - t.segments[i - 1].end)} 未跟踪
                </span>
              )}
            </p>
          ))}
        </div>
      )}
      <h4 className="mt-4">监听目录 · {t.roots.length}</h4>
      <div className="path-list">
        {t.roots.map((p) => (
          <p key={p} className="break">
            {p}
          </p>
        ))}
      </div>
      <h4 className="mt-4">注册表范围</h4>
      <p className="muted mt-1 text-xs leading-relaxed">
        卸载登记、启动项和应用路径优先使用 Windows
        通知，记录变动的值名。约每两秒复查这些位置、常见软件分支和服务。最多保留 30,000 条事件。
      </p>
      {!!t.processes.length && (
        <>
          <h4 className="mt-4">进程 · {t.processes.length}</h4>
          <div className="path-list">
            {t.processes.map((p, i) => (
              <p key={i}>{p}</p>
            ))}
          </div>
        </>
      )}
    </>
  )
}

function TraceDetails({ t }: { t: Trace }) {
  const [coverage, show] = useState(false),
    [selected, choose] = useState<string[]>([])
  const updated = (a: Trace['apps'][number]) =>
    !!t.updates?.includes(a.kind === 'store' ? 'pkg:' + a.family : a.id)
  const current = useAZ((s) => s.apps)
  const stale = (a: Trace['apps'][number]) =>
    !!t.stale?.includes(a.id) ||
    current.some(
      (c) =>
        c.id === a.id && (c.version !== a.version || c.location !== a.location || c.command !== a.command),
    )
  const outdated = t.apps.some((a) => stale(a) && (!t.trial || a.id === t.primary))
  const installed = current.filter(
    (a) => !t.interrupted && t.apps.some((b) => a.id === b.id && !stale(b)) && !locked(a) && !updated(a),
  )
  const close = () => set({ traceOpen: undefined })
  const use = (id: string) => choose((s) => (s.includes(id) ? s.filter((a) => a !== id) : [...s, id]))
  const targets = installed.filter((a) => selected.includes(a.id) && (!t.trial || a.id === t.primary))
  const target = installed.find((a) => a.id === t.primary)
  const trialEnd = async (mode: 'keep' | 'review' | 'uninstall') => {
    if (
      mode !== 'review' &&
      !(await ask(
        mode === 'keep' ? '保留软件并结束记录？' : '结束试用并进入卸载预演？',
        mode === 'keep'
          ? '已保存的阶段仍可回看，结束后不再追加。软件和资料保持原样。'
          : '仅为已确认的试用目标生成卸载预演，实际卸载还需确认。同期其他变化保留。',
        '结束记录',
      ))
    )
      return
    const trace = await safe<Trace>({ op: 'trialDecision', id: t.id, mode })
    if (trace) {
      set({ traceOpen: trace })
      bump()
      if (mode === 'uninstall' && target) await plan([target.id], target.issue ? 'force' : 'normal')
      if (mode === 'keep') toast('已保留软件，试用记录已结束')
    }
  }
  const primary = async (extra: string) => {
    if (
      t.trial &&
      !(await ask(
        '确定试用目标？',
        '仅关联新安装的“' +
          t.apps.find((a) => a.id === extra)?.name +
          '”。其他同期变化只供查看。此记录确认后不能改选。',
        '确认目标',
      ))
    )
      return
    const trace = await safe<Trace>({ op: 'setPrimary', id: t.id, extra })
    if (trace) {
      set({ traceOpen: trace })
      bump()
      toast('已设为主要程序')
    }
  }
  const erase = async () => {
    if (
      !(await ask(
        '清除这份跟踪记录？',
        '会移除事件、阶段和进程证据，无法撤销。安装的软件、时间线摘要、恢复中心和迁移包保持原样。',
        '清除记录',
        true,
      ))
    )
      return
    if (await run<boolean>('清除跟踪记录', { op: 'eraseTrace', id: t.id, flag: true }, false)) {
      set({ traceOpen: undefined })
      bump()
      toast('已清除跟踪记录')
    }
  }
  const append = async (manual: boolean, mode = '') => {
    let path = ''
    if (!manual) {
      try {
        path = (await pick('setup')) || ''
      } catch (e) {
        fail(e)
        return
      }
      if (!path) return
    }
    const extra = manual ? '' : await enhancement()
    if (
      !(await ask(
        '追加到当前跟踪记录？',
        <>
          <p>保留已有事件，并重新建立本次快照。请避免同时运行其他安装程序。</p>
          {path && <div className="confirm-list">将实际运行 {path}</div>}
          {extra && <p>本次使用增强跟踪。</p>}
        </>,
        '追加跟踪',
      ))
    )
      return
    const session = await run<Trace>(
      '建立追加快照',
      { op: 'startMonitor', id: t.id, path, mode, extra, flag: !manual && t.autoStop },
      false,
    )
    if (session) set({ activeTrace: session, traceOpen: undefined })
  }
  return (
    <Modal
      title={
        <>
          {t.trial ? '试用记录' : '跟踪详情'}
          {t.decision && <Pill tone="good">{decisions[t.decision]}</Pill>}
          <Pill tone="brand">{t.total.toLocaleString()} 条</Pill>
        </>
      }
      subtitle={t.title + ' · ' + dateTime(t.start, true) + ' · ' + elapsed(t)}
      wide
      close={close}
      className="trace-modal"
      footer={
        <>
          <div className="grow min-w-0">
            <Button size="sm" variant="ghost" onClick={() => show(!coverage)}>
              <Info />
              {coverage ? '回到事件' : '跟踪范围'}
            </Button>
          </div>
          {t.trial && !t.interrupted && !outdated && !t.decision && (
            <Menu
              items={[
                { label: '记录首次运行', icon: Play, run: () => append(true, 'first') },
                { label: '记录日常使用', icon: Activity, run: () => append(true, 'usage') },
                { label: '手动记录更新', icon: History, run: () => append(true, 'upgrade') },
                { label: '选择更新包并记录', icon: PackageOpen, run: () => append(false, 'upgrade') },
                { label: '追加安装记录', icon: Plus, run: () => append(true, 'install') },
              ]}
            >
              <Button variant="outline">
                <Plus />
                追加阶段
                <ChevronDown />
              </Button>
            </Menu>
          )}
          {!t.trial && !t.interrupted && !outdated && (
            <Menu
              items={[
                { label: '选择更新包或程序', icon: PackageOpen, run: () => append(false) },
                { label: '手动追加跟踪', icon: Activity, run: () => append(true) },
              ]}
            >
              <Button variant="outline">
                <Plus />
                追加
                <ChevronDown />
              </Button>
            </Menu>
          )}
          <Export type="trace" id={t.id} />
          {t.trial && !t.interrupted && !t.decision ? (
            <Menu
              items={[
                { label: '保留软件并结束记录', icon: Check, run: () => trialEnd('keep') },
                { label: '仅查看变化', icon: Eye, run: () => trialEnd('review') },
                {
                  label: '卸载并复查残留',
                  icon: Trash2,
                  disabled: !target,
                  run: () => trialEnd('uninstall'),
                },
              ]}
            >
              <Button>
                结束试用
                <ChevronDown />
              </Button>
            </Menu>
          ) : !t.trial && !coverage && !!installed.length ? (
            <Menu
              items={[
                {
                  label: '常规卸载预演',
                  icon: PackageOpen,
                  disabled: targets.some((a) => !!a.issue),
                  run: () => plan(selected, 'normal'),
                },
                {
                  label: '强制移除预演',
                  icon: ArchiveRestore,
                  disabled: targets.some((a) => a.kind === 'store'),
                  run: () => plan(selected, 'force'),
                },
                { label: '查看影响和备份', icon: ScanSearch, run: () => plan(selected, 'analyse') },
              ]}
            >
              <Button disabled={!targets.length}>
                <Undo2 />
                撤销预演{targets.length ? ' ' + targets.length + ' 款' : ''}
                <ChevronDown />
              </Button>
            </Menu>
          ) : (
            <Button onClick={close}>完成</Button>
          )}
        </>
      }
    >
      {coverage ? (
        <div className="scroll-body">
          <Coverage t={t} />
          <Button size="sm" variant="ghost" onClick={erase}>
            <Trash2 />
            清除跟踪记录
          </Button>
        </div>
      ) : (
        <>
          {t.interrupted ? (
            <Note tone="warn">
              跟踪中断，已找回上次自动保存的事件。缺少安装后的清单比对，不能据此撤销或追加。
            </Note>
          ) : outdated ? (
            <Note tone="warn">
              部分登记已变化、移除或另有新跟踪。旧记录保留供查看，相关软件不能在这里撤销。
            </Note>
          ) : (
            <Note tone={t.warnings.length ? 'warn' : ''}>
              {t.warnings.length ? '部分位置未完整记录。' : ''}
              {t.trial
                ? t.decision
                  ? '试用已结束，保留各阶段和缺口供回看。'
                  : t.primary
                    ? '只处理确认过的试用目标。阶段之间没有跟踪，旧文件未自动备份。'
                    : '请确认本次新增的试用目标。同期其他变化只供查看，不能据此清理。'
                : t.updates?.length
                  ? '更新前的旧版本未备份，不能用卸载回退更新。仅对新装软件提供撤销预演。'
                  : '仅对仍在清单中的新装软件进行撤销预演。同期未确认归属的文件保持原样。'}
            </Note>
          )}
          {t.apps.length > 0 ? (
            <div className="tracked-apps">
              {t.apps.map((a) => (
                <div key={a.id} className="row gap-3">
                  {!t.trial && (
                    <Checkbox
                      checked={selected.includes(a.id)}
                      disabled={!installed.some((i) => i.id === a.id)}
                      aria-label={'选择 ' + a.name}
                      onCheckedChange={() => use(a.id)}
                    />
                  )}
                  <Glyph app={a} size={24} />
                  <strong className="grow ellipsis">{a.name}</strong>
                  {stale(a) ? (
                    <Pill tone="warn">登记已变化</Pill>
                  ) : updated(a) ? (
                    <Pill tone="warn">原有软件更新</Pill>
                  ) : !installed.some((i) => i.id === a.id) ? (
                    <small className="muted">当前不可操作</small>
                  ) : (
                    <Pill tone="good">新增</Pill>
                  )}
                  {t.primary === a.id ? (
                    <Pill tone="brand">{t.trial ? '试用目标' : '主要程序'}</Pill>
                  ) : t.trial && (t.decision || t.primary || !installed.some((i) => i.id === a.id)) ? (
                    <Pill>同期变化</Pill>
                  ) : (
                    <button className="inline-link" onClick={() => primary(a.id)}>
                      {t.trial ? '确认试用目标' : '设为主要程序'}
                    </button>
                  )}
                </div>
              ))}
            </div>
          ) : (
            !t.interrupted && <p className="mt-3 text-sm muted">没有检测到新增或更新的软件登记。</p>
          )}
          <Proof t={t} />
          <Changes trace={t} />
        </>
      )}
    </Modal>
  )
}

function Elapsed({ start }: { start: number }) {
  const [now, update] = useState(Date.now)
  useEffect(() => {
    const timer = window.setInterval(() => update(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [])
  return <h2 className="num">{duration(now - start)}</h2>
}

function Active({ trace: t }: { trace: Trace }) {
  const [coverage, show] = useState(false)
  const stop = async () => {
    if (
      t.pid &&
      !t.finished &&
      !(await ask('提前结束跟踪？', '安装程序可能仍在运行，后续变化不会写入本次记录。', '保存并结束'))
    )
      return
    stopMonitor()
  }
  return (
    <>
      <SectionHeader
        page="monitor"
        subtitle={
          t.trial
            ? t.trialName + ' · 试用 / ' + phases[t.phase || 'install']
            : t.installer
              ? leaf(t.installer)
              : '手动跟踪 · 可切换到其他窗口完成安装'
        }
        actions={
          <>
            <Button variant="ghost" onClick={() => safe({ op: 'tray' })}>
              收起到托盘
            </Button>
            <Button variant="outline" onClick={() => show(true)}>
              <Info />
              范围
            </Button>
            <Button onClick={stop}>
              <Square />
              结束并保存
            </Button>
          </>
        }
      />
      <div className="tool-banner live-banner">
        <div className="grow">
          <div className="row gap-2">
            <span className="live-dot" />
            <strong>{t.finished ? '安装进程已退出' : '正在跟踪'}</strong>
            <svg className="trace-signal" viewBox="0 0 96 22" aria-hidden="true">
              <path
                key={t.total}
                pathLength="100"
                d="M1 11H21L25 7L30 16L36 2L42 20L47 11H61L65 8L70 14L73 11H95"
              />
            </svg>
          </div>
          <div className="row gap-5 mt-1">
            <Elapsed start={t.start} />
            <span className="muted">
              <Count value={t.total} /> 条变化 · {t.roots.length} 个目录
            </span>
          </div>
          <p>显示最近 180 条事件。约每 5 秒加密保存一次草稿。</p>
        </div>
        <OrbitArt type="track" live />
      </div>
      {!!t.warnings.length && (
        <button className="inline-link mt-2" onClick={() => show(true)}>
          <TriangleAlert size={14} />
          查看 {t.warnings.length} 条范围提示
        </button>
      )}
      <Proof t={t} live />
      <Changes trace={t} live />
      <div className="footline">
        <Activity size={14} />
        同期发生的事件可能来自其他应用。
      </div>
      {coverage && (
        <Modal title="跟踪范围" close={() => show(false)}>
          <Coverage t={t} />
        </Modal>
      )}
    </>
  )
}

export default function Monitor() {
  const active = useAZ((s) => s.activeTrace),
    trace = useAZ((s) => s.traceOpen)
  const [trial, showTrial] = useState(false),
    [trialName, updateName] = useState('')
  const [scope, configure] = useState(false),
    [roots, setRoots] = useState<string[]>([]),
    [auto, finish] = useState(false)
  const { rows, loading, failed, reload } = useResource<Trace>('traces')
  const start = async (manual = false, trialMode = false) => {
    let path = '',
      extra = ''
    if (!manual) {
      try {
        path = (await pick('setup')) || ''
      } catch (e) {
        fail(e)
        return
      }
      if (!path) return
      extra = await enhancement()
      if (
        !(await ask(
          '启动安装包并跟踪？',
          <>
            <p>请核对来源，安装包将实际运行。{extra ? '本次使用增强跟踪。' : ''}</p>
            <div className="confirm-list">{path}</div>
            <p>{auto ? '检测到安装进程及子进程退出后，将尝试自动结束。' : '安装完成后请手动结束跟踪。'}</p>
          </>,
          '运行并跟踪',
        ))
      )
        return
    }
    const session = await run<Trace>(
      '建立安装前快照',
      {
        op: 'startMonitor',
        path,
        extra,
        paths: roots,
        mode: trialMode ? 'install' : '',
        name: trialMode ? trialName.trim() : '',
        flag: !manual && auto,
      },
      false,
    )
    if (session) {
      showTrial(false)
      updateName('')
      set({ activeTrace: session })
    }
  }
  const add = async () => {
    try {
      const path = await pick('folder')
      if (path) setRoots([...new Set([...roots, path])])
    } catch (e) {
      fail(e)
    }
  }
  if (active) return <Active trace={active} />
  return (
    <>
      <SectionHeader
        page="monitor"
        subtitle="记录安装期间的文件、注册表和软件清单变化"
        actions={
          <>
            <Button variant="secondary" onClick={() => showTrial(true)}>
              <FlaskConical />
              开始试用
            </Button>
            <Button variant="outline" onClick={() => configure(true)}>
              <Settings2 />
              跟踪设置{roots.length ? ' · ' + roots.length : ''}
            </Button>
          </>
        }
      />
      <div className="tool-banner track-banner">
        <div className="grow min-w-0">
          <h2>从安装前开始记录</h2>
          <p>
            选择本地 EXE 或 MSI，或先跟踪再自行安装。
            <br />
            安装完成后，可核对多款软件的变更与影响。
          </p>
          <div className="row gap-2.5">
            <Button onClick={() => start()}>
              <PackageOpen />
              选择安装包
            </Button>
            <Button variant="outline" onClick={() => start(true)}>
              <Play />
              手动跟踪
            </Button>
          </div>
        </div>
        <OrbitArt type="track" />
      </div>
      <div className="tool-tabs bar">
        <h3>跟踪记录</h3>
        <small className="muted">最近 {rows.length} 次</small>
        <div className="spacer" />
        <ServicePanel />
      </div>
      {loading ? (
        <Loading />
      ) : !rows.length ? (
        <Empty
          icon={History}
          title={failed ? '跟踪记录读取失败' : '还没有跟踪记录'}
          hint="结束跟踪后，可以在此查看、导出或预演撤销。"
        >
          {failed && <Button onClick={reload}>重新读取</Button>}
        </Empty>
      ) : (
        <VirtualList
          items={rows}
          itemKey={(t) => t.id}
          height={72}
          render={(t) => (
            <button className="tool-row trace-history w-full text-left" onClick={() => openTrace(t.id)}>
              <span className="small-mark">
                {t.interrupted ? <TriangleAlert /> : t.trial ? <FlaskConical /> : <Activity />}
              </span>
              <div className="grow min-w-0">
                <strong className="block ellipsis">{t.title}</strong>
                <p>
                  {dateTime(t.start)} · {elapsed(t)}
                  {t.segments?.length > 1 ? ' · ' + t.segments.length + ' 次跟踪' : ''}
                </p>
              </div>
              {t.interrupted ? (
                <Pill tone="warn">中断 · 只读</Pill>
              ) : t.trial ? (
                <Pill tone={t.decision ? 'good' : 'brand'}>
                  {t.decision ? decisions[t.decision] : '试用中 · 已暂停'}
                </Pill>
              ) : (
                <small className="muted">{t.apps.length} 款软件</small>
              )}
              <Pill tone="brand">{t.total} 条事件</Pill>
              <ChevronRight size={16} />
            </button>
          )}
        />
      )}
      <div className="footline">
        <Info size={14} />
        使用目录监听、注册表通知与快照，部分瞬时变动可能遗漏。跟踪记录仅保存在本机。
      </div>
      <AnimatePresence>
        {trial && (
          <Modal
            key="trial"
            title="开始一次试用"
            subtitle="先记录安装，再按需追加首次运行和更新"
            close={() => showTrial(false)}
            footer={
              <>
                <Button variant="outline" disabled={!trialName.trim()} onClick={() => start(true, true)}>
                  <Play />
                  手动开始
                </Button>
                <Button disabled={!trialName.trim()} onClick={() => start(false, true)}>
                  <PackageOpen />
                  选择安装包
                </Button>
              </>
            }
          >
            <label className="grid gap-2 mb-4">
              试用软件名称
              <Input
                placeholder="例如 Tiny Planet"
                value={trialName}
                maxLength={80}
                onChange={(e) => updateName(e.target.value)}
              />
            </label>
            <Note>
              按下开始后记录选定范围的文件和登记变化。完成安装后请保存本段，并在清单里确认实际试用目标。未开始的时段不会记录。
            </Note>
            <p className="muted mt-3 text-sm">
              本功能不隔离软件运行，也不会延长试用期限。请核实软件来源，并提前备份重要内容。
            </p>
          </Modal>
        )}
        {trace && <TraceDetails t={trace} key={trace.id} />}
        {scope && (
          <Modal
            key="scope"
            title="跟踪设置"
            close={() => configure(false)}
            footer={<Button onClick={() => configure(false)}>完成</Button>}
          >
            <div className="bar">
              <div className="grow min-w-0">
                <h4>安装完成后自动结束</h4>
                <p className="muted mt-1 text-xs">仅在轻卸启动安装包时有效。独立服务进程可能仍在运行。</p>
              </div>
              <Toggle checked={auto} change={finish} label="安装完成后自动结束" />
            </div>
            <div className="bar mt-5">
              <h4>附加监听目录</h4>
              <Button size="sm" variant="outline" onClick={add}>
                <FolderPlus />
                添加目录
              </Button>
            </div>
            <p className="muted text-xs mt-2 mb-4 leading-relaxed">
              默认包含应用数据、ProgramData、桌面和 Program Files。应用将安装在其他磁盘时，可添加对应目录。
            </p>
            {roots.map((dir) => (
              <div className="bar mt-2" key={dir}>
                <small className="break">{dir}</small>
                <IconButton label="移除目录" onClick={() => setRoots(roots.filter((p) => p !== dir))}>
                  <X size={14} />
                </IconButton>
              </div>
            ))}
            <Note>跟踪范围仅用于本页会话。避免同时安装无关软件，以减少未归属事件。</Note>
          </Modal>
        )}
      </AnimatePresence>
    </>
  )
}
