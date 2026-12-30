import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { motion } from 'motion/react'
import {
  ArrowLeft,
  ArrowRight,
  ArrowRightLeft,
  CircleCheckBig,
  FolderOpen,
  History,
  ShieldCheck,
  ChevronRight,
  RefreshCw,
  HardDrive,
  Check,
} from 'lucide-react'
import { ask, bump, fail, reveal, run, safe, toast } from '@/lib/state'
import { pick } from '@/lib/api'
import { useMotionEnabled } from '@/lib/appearance'
import { bytes, dateTime, sum } from '@/lib/utils'
import { toggleSet } from '@/lib/transfer'
import { Button, Checkbox, Empty, Note, Pill, IconButton, easing } from './common'
import './Relocate.css'

const methods = {
  retry: '调整后重试',
  portable: '直接复制',
  junction: '保留旧路径',
  official: 'Windows 移动',
  launcher: '平台移动',
  manual: '手动重装',
  skip: '本次跳过',
}
const stages: Record<string, string> = {
  copying: '复制待核对',
  staged: '副本已验证',
  switching: '切换待检查',
  saved: '已保留源副本',
  active: '等你试用',
  tested: '已确认试用',
  releasing: '释放待核对',
  released: '已释放旧副本',
  finished: '已结束管理',
  preparing: '搬回待核对',
  returning: '搬回待核对',
  returned: '已搬回',
  cancelled: '已取消切换',
  error: '未切换',
  verified: '平台登记已更新',
}
type Move = {
  id: string
  appId: string
  name: string
  version: string
  method: keyof typeof methods
  reason: string
  from: string
  to: string
  backup: string
  stage: string
  time: number
  size: number
  used: number
  files: number
  freed: number
  freeChange?: number | null
  tried: boolean
  shortcuts: string[]
  recovery: string
  temporary: string
  detail: string
}
type Queue = { id: string; rows: Move[] }
function ready(row: Move) {
  return ['portable', 'junction'].includes(row.method)
}
function focus(rows: Move[], id: string) {
  return [...rows].sort((a, b) => Number(b.id === id) - Number(a.id === id) || b.time - a.time)
}
function Paths({ row: r }: { row: Move }) {
  const live = ['active', 'tested', 'releasing', 'released', 'returning', 'preparing'].includes(r.stage)
  const path = (title: string, p: string, open = false) =>
    p ? (
      <div className="azm-path">
        <span>{title}</span>
        <span title={p}>{p}</span>
        {open && (
          <IconButton label={'打开' + title + ' ' + r.name} onClick={() => reveal(p)}>
            <FolderOpen size={15} />
          </IconButton>
        )}
      </div>
    ) : null
  return (
    <div className="azm-paths" data-plan={r.stage === 'plan' || undefined}>
      {path('原路径', r.from)}
      {path(
        r.stage === 'plan' ? '计划位置' : '新位置',
        r.to,
        live || r.stage === 'returned' || r.stage === 'verified',
      )}
      {r.backup !== r.from &&
        ['saved', 'active', 'tested', 'releasing'].includes(r.stage) &&
        path('旧副本', r.backup)}
      {!['plan', 'active', 'tested', 'released', 'returned'].includes(r.stage) &&
        path('临时位置', r.temporary)}
      {r.recovery !== r.backup && path('搬回副本', r.recovery)}
      {!!r.shortcuts.length && (
        <details>
          <summary>原路径仍被 {r.shortcuts.length} 个快捷方式引用</summary>
          {r.shortcuts.map((p) => (
            <p key={p}>{p}</p>
          ))}
        </details>
      )}
    </div>
  )
}
function Heading({ row: r, children }: { row: Move; children?: ReactNode }) {
  return (
    <div className="azm-heading">
      {children}
      <strong>{r.name}</strong>
      <Pill tone={ready(r) ? 'brand' : ''}>{methods[r.method]}</Pill>
      {r.stage === 'plan' && !!r.files && (
        <span>
          {r.files} 个文件 · {bytes(r.size)}
        </span>
      )}
      {r.stage !== 'plan' && (
        <span key={r.stage} className="azm-state" role="status">
          <Pill tone={['released', 'verified', 'returned', 'tested'].includes(r.stage) ? 'good' : 'warn'}>
            {stages[r.stage]}
          </Pill>
        </span>
      )}
    </div>
  )
}
type Picker = (selected: Set<string>, select: (v: Set<string>) => void) => ReactNode
export function Relocate({
  seed,
  renderPicker,
  backup,
}: {
  seed?: { ids: string[]; move?: string }
  renderPicker: Picker
  backup: (ids: string[]) => void
}) {
  const animated = useMotionEnabled()
  const toolbar = useRef<HTMLDivElement>(null)
  const [apps, select] = useState(new Set(seed?.ids)),
    [base, choose] = useState('')
  const [queue, plan] = useState<Queue>(),
    [history, save] = useState<Move[]>([]),
    [log, show] = useState(seed?.move === 'history')
  const [selected, mark] = useState(new Set<string>()),
    [approved, approve] = useState(false)
  const rows = queue?.rows || [],
    chosen = rows.filter((r) => selected.has(r.id))
  const junction = chosen.some((r) => r.method === 'junction')
  const view = log ? 'history' : queue ? 'preview' : 'choose'
  const previous = useRef(view)
  useLayoutEffect(() => {
    if (previous.current === view) return
    previous.current = view
    if (document.activeElement === document.body) {
      toolbar.current?.querySelector('button')?.focus({ preventScroll: true })
    }
  }, [view])
  const entrance = (i: number) =>
    animated && i < 4
      ? {
          initial: { opacity: 0.55, y: 10, scale: 0.99 },
          animate: { opacity: 1, y: 0, scale: 1 },
          transition: { delay: i * 0.035, duration: 0.27, ease: easing },
        }
      : { initial: false as const }
  async function reload(id = '') {
    const h = await safe<Move[]>({ op: 'moveHistory' })
    if (h) save(focus(h, id))
  }
  useEffect(() => {
    void reload()
  }, [])
  async function browse() {
    try {
      const dir = await pick('folder')
      if (dir) choose(dir)
    } catch (e) {
      fail(e)
    }
  }
  async function preview() {
    const next = await run<Queue>('检查位置、依赖、权限和磁盘', {
      op: 'movePlan',
      ids: [...apps],
      path: base,
    })
    if (next) {
      plan(next)
      mark(new Set())
      approve(false)
    }
  }
  async function perform() {
    if (!queue || !selected.size || (junction && !approved)) return
    const note = junction
      ? '原路径和新位置会访问同一份文件。目标盘离线会导致软件不可用，升级或卸载前可能要先搬回。'
      : '请从新位置打开软件试用。原位置仍是独立副本。'
    if (
      !(await ask(
        '确认换盘 ' + chosen.length + ' 款软件？',
        note + ' 旧副本会保留，确认试用后才可单独释放。请先关闭正在使用的软件。',
        '复制并校验',
        true,
      ))
    )
      return
    const result = await run<Move[]>('复制校验并切换路径', {
      op: 'moveRun',
      id: queue.id,
      ids: [...selected],
      flag: approved,
    })
    plan(undefined)
    mark(new Set())
    approve(false)
    bump()
    await reload(result?.[0]?.id)
    show(true)
  }
  async function action(r: Move, op: string, title: string, detail = '') {
    if (detail && !(await ask(title + ' · ' + r.name, detail, '确认' + title, true))) return
    const result = await run<Move>(title, { op, id: r.id, flag: !!detail }, op !== 'moveTested')
    await reload(r.id)
    bump()
    if (result) toast(result.detail || stages[result.stage])
  }
  function retry(ids: string[]) {
    show(false)
    plan(undefined)
    select(new Set(ids))
    mark(new Set())
    approve(false)
  }
  async function verify(r: Move) {
    const updated = await run<Move>('读取最新平台登记', { op: 'moveOfficial', id: queue?.id, extra: r.id })
    if (updated) {
      await reload(r.id)
      bump()
      show(true)
    }
  }
  const failed = history.filter((r) => r.stage === 'error').map((r) => r.appId)
  if (log)
    return (
      <>
        <div className="azm-toolbar" ref={toolbar} key={view}>
          <Button size="sm" variant="outline" onClick={() => show(false)}>
            <ArrowLeft />
            返回换盘
          </Button>
          <strong>换盘记录</strong>
          <div className="spacer" />
          {!!failed.length && (
            <Button size="sm" variant="ghost" onClick={() => retry(failed)}>
              重选失败项
            </Button>
          )}
          <IconButton label="刷新换盘记录" onClick={() => reload()}>
            <RefreshCw size={16} />
          </IconButton>
        </div>
        {!history.length ? (
          <Empty icon={ArrowRightLeft} title="还没有换盘记录" hint="完成检查后再决定是否复制。" />
        ) : (
          <div className="azt-scroll" key={history[0].id}>
            {history.map((r, index) => {
              const active = ['active', 'tested', 'released'].includes(r.stage),
                incomplete = [
                  'copying',
                  'staged',
                  'switching',
                  'saved',
                  'returning',
                  'preparing',
                  'releasing',
                ].includes(r.stage)
              return (
                <motion.section key={r.id} className="azm-card" {...entrance(index)}>
                  <Heading row={r} />
                  <p>
                    {dateTime(r.time)} · {r.version || '未知版本'} · 已释放旧副本占用 {bytes(r.freed)}
                  </p>
                  {r.freeChange != null && (
                    <p>
                      原盘空闲空间变化 {r.freeChange >= 0 ? '+' : '−'}
                      {bytes(Math.abs(r.freeChange))} · 含同时发生的其他磁盘活动
                    </p>
                  )}
                  <Paths row={r} />
                  {r.stage === 'active' && (
                    <Note>请从新位置试用，检查启动、打开资料、保存和更新。完成后正常退出软件。</Note>
                  )}
                  {r.stage === 'returned' && <Note>新位置仍保留独立副本。两处的文件不会再同步。</Note>}
                  {r.detail && <p className="azm-message">{r.detail}</p>}
                  <div className="azm-options">
                    {(active || incomplete) && (
                      <Button variant="outline" size="sm" onClick={() => action(r, 'moveCheck', '检查状态')}>
                        <ShieldCheck />
                        检查状态
                      </Button>
                    )}
                    {incomplete && (
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() =>
                          action(
                            r,
                            'moveRepair',
                            '修复记录',
                            '核对磁盘身份和旧副本，必要时将原目录或原联接放回空闲位置。未完成的文件副本将保留。',
                          )
                        }
                      >
                        修复记录
                      </Button>
                    )}
                    {r.stage === 'active' && (
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() =>
                          action(
                            r,
                            'moveTested',
                            '试用通过',
                            '我已手动从新位置启动并验证功能。本次只记录试用结果。',
                          )
                        }
                      >
                        <Check />
                        试用通过
                      </Button>
                    )}
                    {active && (
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() =>
                          action(
                            r,
                            'moveReturn',
                            '搬回',
                            r.stage === 'released'
                              ? '将新位置的最新文件复制回原盘并验证。新位置仍保留独立副本。'
                              : '将原位置恢复为换盘前的版本。在新位置做出的修改仍留在新位置，不会合并到旧版本。',
                          )
                        }
                      >
                        搬回
                      </Button>
                    )}
                    {['tested', 'releasing'].includes(r.stage) && (
                      <Button
                        variant="destructive"
                        size="sm"
                        onClick={() =>
                          action(
                            r,
                            'moveRelease',
                            '释放旧副本',
                            '将永久删除核对一致的旧副本，预计释放 ' +
                              bytes(r.used) +
                              '。以后搬回需要新位置可读且原盘空间充足。请先保留独立备份。',
                          )
                        }
                      >
                        {r.stage === 'releasing' ? '继续释放' : '释放旧副本'}
                      </Button>
                    )}
                    {r.stage === 'released' && r.method === 'portable' && (
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() =>
                          action(
                            r,
                            'moveFinish',
                            '结束管理',
                            '新位置的绿色软件将独立保留，之后可自行移动。轻卸会保留记录，结束后无法再通过此记录搬回。',
                          )
                        }
                      >
                        结束管理
                      </Button>
                    )}
                    {r.stage === 'error' && (
                      <Button variant="outline" size="sm" onClick={() => retry([r.appId])}>
                        重新检查
                      </Button>
                    )}
                  </div>
                </motion.section>
              )
            })}
          </div>
        )}
      </>
    )
  return (
    <>
      <div className="azm-toolbar" ref={toolbar} key={view}>
        {queue ? (
          <Button size="sm" variant="outline" onClick={() => plan(undefined)}>
            <ArrowLeft />
            重新选择
          </Button>
        ) : (
          <button onClick={browse} className="azm-destination" data-chosen={!!base || undefined}>
            <HardDrive size={17} />
            <span className="ellipsis" title={base}>
              {base || '选择其他盘的目标文件夹'}
            </span>
            <ChevronRight size={15} />
          </button>
        )}
        {queue && (
          <strong className="ellipsis" title={base}>
            {base}
          </strong>
        )}
        <div className="spacer" />
        <Button variant="ghost" size="sm" onClick={() => show(true)}>
          <History />
          换盘记录
        </Button>
      </div>
      {!queue ? (
        <>
          {renderPicker(apps, select)}
          <div className="azt-foot">
            <div className="azt-total" role="status">
              已选 <b key={apps.size}>{apps.size}</b> 款 · 先检查，不移动文件
            </div>
            <Button onClick={base ? preview : browse} disabled={!!base && (!apps.size || apps.size > 200)}>
              {base ? '检查能否换盘' : '选择目标文件夹'}
              <ArrowRight />
            </Button>
          </div>
        </>
      ) : (
        <>
          <div className="azt-scroll">
            {rows.map((r, i) => (
              <motion.section
                key={r.id}
                className="azm-card"
                data-picked={selected.has(r.id) || undefined}
                {...entrance(i)}
              >
                <Heading row={r}>
                  {ready(r) ? (
                    <Checkbox
                      aria-label={'换盘 ' + r.name}
                      checked={selected.has(r.id)}
                      onCheckedChange={() => {
                        mark(toggleSet(selected, [r.id]))
                        approve(false)
                      }}
                    />
                  ) : (
                    <ArrowRightLeft size={16} />
                  )}
                </Heading>
                <p>{r.reason}</p>
                <Paths row={r} />
                {r.method !== 'skip' && (
                  <div className="azm-options">
                    {r.method === 'official' && (
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => safe({ op: 'settings', mode: 'apps' })}
                      >
                        打开系统设置
                      </Button>
                    )}
                    {['official', 'launcher'].includes(r.method) && (
                      <Button size="sm" variant="outline" onClick={() => verify(r)}>
                        核对平台位置
                      </Button>
                    )}
                    <Button size="sm" variant="ghost" onClick={() => backup([r.appId])}>
                      先备份资料
                    </Button>
                  </div>
                )}
              </motion.section>
            ))}
          </div>
          {junction && (
            <label className="azm-ack">
              <Checkbox checked={approved} onCheckedChange={(v) => approve(v === true)} />
              我了解原路径仍会修改或删除目标盘上的文件，目标盘需保持连接。
            </label>
          )}
          <div className="azt-foot">
            <div className="azt-total" role="status">
              {chosen.length
                ? '已选 ' + chosen.length + ' 款 · 复制 ' + bytes(sum(chosen, (r) => r.size))
                : '可免重装 ' + rows.filter(ready).length + ' 款'}
            </div>
            {rows.some((r) => r.method !== 'skip') && (
              <Button
                variant="outline"
                onClick={() => backup(rows.filter((r) => r.method !== 'skip').map((r) => r.appId))}
              >
                批量备份
              </Button>
            )}
            <Button disabled={!chosen.length || (junction && !approved)} onClick={perform}>
              <CircleCheckBig />
              确认换盘
            </Button>
          </div>
        </>
      )}
    </>
  )
}
