import { GraphLaunch, LookupProof } from './Connections'
import { useRef, useState } from 'react'
import { deferredView } from '@/lib/deferredView'
import { motion, AnimatePresence } from 'motion/react'
import {
  Database,
  Crosshair,
  Settings2,
  FolderSync,
  HardDrive,
  PackageMinus,
  FolderOpen,
  ChevronRight,
  Layers,
  Copy,
  ArrowUpRight,
  FileSearch,
  Unplug,
  Trash2,
  ListTree,
  Puzzle,
  Boxes,
  FolderSearch,
  AppWindow,
} from 'lucide-react'
import { bytes, kindText, locked, matches, leaf } from '@/lib/utils'
import { useMotionEnabled } from '@/lib/appearance'
import { Families } from './Families'
import {
  beginMove,
  beginTransfer,
  go,
  useAZ,
  get,
  safe,
  set,
  copyText,
  registration,
  inspectDrop,
  plan,
  reveal,
} from '@/lib/state'
import { Glyph, Modal, Button, Pill, IconButton, Note, Empty, SearchField } from './common'
import type { AppInfo, Lookup, WindowTarget, Trace } from '@/lib/types'
import { libraryFocus } from '@/pages/Library'
import './inspection.css'

function Detail({ a }: { a: AppInfo }) {
  const all = useAZ((s) => s.apps)
  const relatives = a.publisher
    ? all.filter((other) => other.publisher === a.publisher && other.id !== a.id)
    : []
  const simple = !a.issue && !locked(a) && a.kind !== 'portable'
  const close = () => set({ detail: undefined })
  const run = (mode: 'normal' | 'force' | 'cache' | 'entry' | 'analyse' | 'reset') => plan([a.id], mode)
  return (
    <Modal
      side
      className="inspect-drawer"
      title="软件详情"
      close={close}
      footer={
        <>
          <Button variant="outline" onClick={() => run('analyse')}>
            <FileSearch />
            预演与占用
          </Button>
          {simple ? (
            <Button onClick={() => run('normal')}>
              <PackageMinus />
              卸载软件
            </Button>
          ) : !locked(a) && a.kind !== 'store' ? (
            <Button variant="destructive" onClick={() => run('force')}>
              强制移除
            </Button>
          ) : (
            <Button onClick={close}>完成</Button>
          )}
        </>
      }
    >
      <div className="detail-brand">
        <Glyph app={a} size={52} />
        <div className="min-w-0 grow">
          <h3 className="break">{a.name}</h3>
          <p className="muted break">{a.publisher || '发布者未登记'}</p>
          <div className="row gap-2 flex-wrap mt-2">
            <Pill tone="brand">{kindText[a.kind]}</Pill>
            {a.msi && <Pill>MSI</Pill>}
            {a.traced && <Pill tone="good">已跟踪</Pill>}
            {a.arch && <Pill>{a.arch}</Pill>}
            {a.system && <Pill>系统组件</Pill>}
            {a.hidden && <Pill>隐藏</Pill>}
          </div>
        </div>
      </div>
      {(a.blocked || a.issue) && <Note tone={a.blocked ? '' : 'warn'}>{a.blocked || a.issue}</Note>}
      <dl className="inspect-summary data-type">
        <div>
          <dt>当前版本</dt>
          <dd className="break">{a.version || '未登记'}</dd>
        </div>
        <div>
          <dt>登记大小</dt>
          <dd className="break">{bytes(a.bytes, '未知')}</dd>
        </div>
        <div>
          <dt>{a.dateSource === 'registry' ? '登记更新' : '安装日期'}</dt>
          <dd className="break">
            {a.dateSource === 'registry' && a.installed ? '≈ ' : ''}
            {a.installed || '未知'}
          </dd>
        </div>
      </dl>
      {a.dateSource === 'registry' && (
        <p className="muted text-xs mt-2">
          未登记安装日期。≈ 表示卸载登记最后修改时间，可能是更新软件时写入的。
        </p>
      )}
      <dl className="details">
        {[
          ['安装目录', a.location],
          ['卸载登记', a.registry],
          ['软件包', a.package],
          ['卸载命令', a.command],
        ].map(
          ([label, content]) =>
            content && (
              <div key={label}>
                <dt>{label}</dt>
                <dd className="break">{content}</dd>
                <IconButton className="small" label={'复制' + label} onClick={() => copyText(content)}>
                  <Copy size={14} />
                </IconButton>
              </div>
            ),
        )}
      </dl>
      <h4 className="section-heading">关联检查</h4>
      <GraphLaunch id={a.id} />
      {a.traced && (
        <button
          className="action-link"
          onClick={async () => {
            const t = await safe<Trace>({ op: 'traceFor', id: a.id })
            if (t) {
              go('monitor')
              set({ traceOpen: t })
            }
          }}
        >
          <ListTree />
          查看安装跟踪记录
          <ChevronRight />
        </button>
      )}
      {a.registry && (
        <button className="action-link" aria-haspopup="dialog" onClick={() => registration(a.id)}>
          <Database />
          查看注册表项
          <ChevronRight />
        </button>
      )}
      {a.location && (
        <button className="action-link" onClick={() => reveal(a.location)}>
          <FolderOpen />
          打开安装目录
          <ArrowUpRight />
        </button>
      )}
      <button className="action-link" onClick={() => go('startup', a.name)}>
        <Puzzle />
        检查关联启动项、服务和任务
        <ChevronRight />
      </button>
      <button className="action-link" onClick={() => set({ detail: undefined, familySeed: [a.id] })}>
        <Boxes />
        查看软件家族
        <ChevronRight />
      </button>
      {a.publisher && (
        <button
          className="action-link"
          onClick={() => {
            close()
            libraryFocus('all', a.publisher)
          }}
        >
          <Boxes />
          同一发布者的软件 ({relatives.length + 1})<ChevronRight />
        </button>
      )}
      <h4 className="section-heading">备份与迁移</h4>
      <button className="action-link" onClick={() => beginTransfer([a.id])}>
        <FolderSync />
        备份资料与重装保护
        <ChevronRight />
      </button>
      <button className="action-link" onClick={() => beginMove([a.id])}>
        <HardDrive />
        同机换盘
        <ChevronRight />
      </button>
      {!locked(a) && (
        <>
          <h4 className="section-heading">更多处理方式</h4>
          <button className="action-link" onClick={() => set({ detail: undefined, ruleSeed: a.id })}>
            <Layers />
            清理规则
            <ChevronRight />
          </button>
          {a.kind === 'desktop' && (
            <button className="action-link" onClick={() => run('reset')}>
              <Settings2 />
              重置软件设置
              <ChevronRight />
            </button>
          )}
          <button className="action-link" onClick={() => run('cache')}>
            <Layers />
            仅清理缓存和日志
            <ChevronRight />
          </button>
          {a.kind !== 'store' && (
            <button className="action-link" onClick={() => run('force')}>
              <Trash2 />
              强制移除预演
              <ChevronRight />
            </button>
          )}
          {a.kind === 'desktop' && !a.msi && a.invalid && (
            <button className="action-link" onClick={() => run('entry')}>
              <Unplug />
              仅移除失效登记
              <ChevronRight />
            </button>
          )}
        </>
      )}
    </Modal>
  )
}

function LookupDialog({ data }: { data: Lookup }) {
  const close = () => set({ lookup: undefined })
  const all = useAZ((s) => s.apps)
  const matches = data.matches.map((m) => ({ app: all.find((a) => a.id === m.id), reason: m.reason }))
  if (data.portable) matches.push({ app: data.portable, reason: '未找到卸载登记，已识别为独立程序候选' })
  return (
    <Modal className="inspect-lookup" title="识别结果" close={close}>
      <div className="path-box">
        <FolderSearch size={16} />
        <span className="break">{data.path}</span>
      </div>
      <LookupProof hit={data} />
      {matches.length ? (
        <>
          <p className="mt-4 mb-2 text-sm muted">找到 {matches.length} 个候选，请核对后查看详情</p>
          {matches.map(
            ({ app: a, reason }) =>
              a && (
                <button
                  key={a.id}
                  className="result-link"
                  onClick={() => set({ lookup: undefined, detail: a })}
                >
                  <Glyph app={a} />
                  <div className="min-w-0 grow">
                    <strong className="ellipsis">{a.name}</strong>
                    <div className="muted break">{reason}</div>
                  </div>
                  <ChevronRight size={15} />
                </button>
              ),
          )}
        </>
      ) : (
        <Empty
          icon={FolderSearch}
          title="未发现明确的所属软件"
          hint="可以对这个位置进行目录扫描，寻找绿色程序和 MOD 线索。"
        >
          <Button onClick={() => go('discover', data.directory)}>
            <FileSearch />
            检查这个位置
          </Button>
        </Empty>
      )}
    </Modal>
  )
}
function WindowPicker() {
  const animate = useMotionEnabled()
  const [active, hold] = useState(false)
  const [target, show] = useState<WindowTarget | null>(null)
  const session = useRef({ pointer: -1, trial: 0, last: 0 })
  const reset = () => {
    session.current.pointer = -1
    session.current.trial++
    hold(false)
    show(null)
  }
  const sample = async (id: number) => {
    const s = session.current
    if (s.pointer !== id || performance.now() - s.last < 95) return
    s.last = performance.now()
    const n = ++s.trial
    const result = await safe<WindowTarget | null>({ op: 'cursorWindow' })
    if (n === s.trial && id === s.pointer) show(result || null)
  }
  return (
    <div className="window-pick" data-active={active}>
      <motion.button
        className="picker-handle"
        aria-label="拖动准星定位窗口"
        whileHover={animate && !active ? { scale: 1.06 } : undefined}
        animate={{ scale: animate && active ? 0.92 : 1 }}
        transition={animate ? { type: 'spring', stiffness: 510, damping: 23 } : { duration: 0 }}
        onPointerDown={(e) => {
          if (!e.isPrimary || e.button !== 0) return
          e.currentTarget.setPointerCapture(e.pointerId)
          session.current.pointer = e.pointerId
          session.current.last = 0
          hold(true)
        }}
        onPointerMove={(e) => {
          if (active) void sample(e.pointerId)
        }}
        onPointerCancel={reset}
        onLostPointerCapture={(e) => {
          if (e.pointerId === session.current.pointer) reset()
        }}
        onPointerUp={async (e) => {
          if (e.pointerId !== session.current.pointer) return
          reset()
          const n = session.current.trial
          const found = await safe<WindowTarget | null>({ op: 'cursorWindow' })
          if (found && get().windows && n === session.current.trial) await inspectDrop([found.path])
        }}
        onClick={(e) => {
          if (e.detail === 0) e.currentTarget.closest('.modal')?.querySelector('input')?.focus()
        }}
      >
        <motion.span
          animate={{ rotate: animate && active ? 90 : 0 }}
          transition={{ duration: animate ? 0.18 : 0 }}
        >
          <Crosshair size={25} />
        </motion.span>
      </motion.button>
      <div className="grow min-w-0">
        <b className="block ellipsis">
          {active ? target?.name || '将准星移到其他窗口上' : '按住准星，拖到目标窗口'}
        </b>
        <small className="block muted ellipsis">
          {target ? leaf(target.path) + ' · 松开后识别所属软件' : '也可以直接在下方列表中选择'}
        </small>
      </div>
    </div>
  )
}
function WindowDialog({ list }: { list: WindowTarget[] }) {
  const [query, input] = useState('')
  const items = list.filter((x) => matches(query, x.name, x.path))
  return (
    <Modal
      title="从运行窗口定位"
      className="inspect-window"
      subtitle="选择一个窗口，读取它的进程路径并匹配软件"
      close={() => set({ windows: undefined })}
    >
      <WindowPicker />
      <SearchField placeholder="窗口标题或进程路径" value={query} onChange={input} />
      <div className="mt-3">
        {items.map((w) => (
          <button
            className="result-link"
            key={w.pid + w.name}
            title={w.path}
            onClick={() => inspectDrop([w.path])}
          >
            <AppWindow size={19} />
            <div className="min-w-0 grow">
              <strong className="ellipsis">{w.name}</strong>
              <div className="ellipsis muted">
                {leaf(w.path)} · PID {w.pid}
              </div>
            </div>
            <ChevronRight size={15} />
          </button>
        ))}
        {!items.length && (
          <Empty title={query ? '没有符合条件的窗口' : '没有可识别的窗口'}>
            {query && (
              <Button variant="outline" onClick={() => input('')}>
                清除筛选
              </Button>
            )}
          </Empty>
        )}
      </div>
    </Modal>
  )
}
const Rules = deferredView(async () => (await import('./Rules')).Rules)
export function InspectDialogs() {
  const rules = useAZ((s) => s.ruleSeed)
  const family = useAZ((s) => s.familySeed)
  const lookup = useAZ((s) => s.lookup),
    windows = useAZ((s) => s.windows),
    detail = useAZ((s) => s.detail)
  return (
    <AnimatePresence mode="wait">
      {rules !== undefined && <Rules key="rules" seed={rules} />}
      {family && <Families key="family" seed={family} />}
      {detail && <Detail key={detail.id} a={detail} />}
      {lookup && <LookupDialog key="lookup" data={lookup} />}
      {windows && <WindowDialog key="windows" list={windows} />}
    </AnimatePresence>
  )
}
