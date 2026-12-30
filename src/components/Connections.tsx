import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  Network,
  ArrowRight,
  Layers3,
  ShieldCheck,
  FileSearch,
  ChevronLeft,
  ChevronRight,
  Check,
  Box,
  ScanEye,
  Clock3,
  Share2,
} from 'lucide-react'
import type { Lookup, Plan, ReferenceLink } from '@/lib/types'
import {
  branches,
  lookupRows,
  impacts,
  referenceTitle,
  relatedRows,
  groupFor,
  shared,
  type Branch,
} from '@/lib/evidence'
import { bytes, leaf } from '@/lib/utils'
import { run } from '@/lib/state'
import { useMotionEnabled } from '@/lib/appearance'
import { Button, Modal, Tabs, Note, Pill, Empty, IconButton, SearchField, easing } from './common'
import './connections.css'

function ProofLines({ links }: { links: ReferenceLink[] }) {
  const [limit, more] = useState(10)
  return (
    <div className="proof-list">
      {links.slice(0, limit).map((l, n) => (
        <div key={n} className="proof-row">
          <div className="row gap-2 flex-wrap">
            <Pill tone={l.level === 'direct' ? 'brand' : l.level === 'candidate' ? 'warn' : ''}>
              {referenceTitle(l)}
            </Pill>
            <strong className="break">{l.name}</strong>
            {l.level === 'candidate' && <small>候选</small>}
          </div>
          <p className="break">{l.source}</p>
          {l.path && l.path !== l.source && <p className="break">{l.path}</p>}
        </div>
      ))}
      {links.length > limit && (
        <button className="inline-link" onClick={() => more(limit + 20)}>
          继续查看 · 另有 {links.length - limit} 条依据
        </button>
      )}
    </div>
  )
}
export function GraphLaunch({ id }: { id: string }) {
  const [data, show] = useState<Plan>()
  return (
    <>
      <button
        className="action-link"
        aria-haspopup="dialog"
        onClick={async () => {
          const v = await run<Plan>('核对资源与其他使用者', { op: 'plan', ids: [id], mode: 'analyse' })
          if (v) show(v)
        }}
      >
        <Network />
        软件关联图谱
        <ChevronRight />
      </button>
      <AnimatePresence>{data && <Connections data={data} close={() => show(undefined)} />}</AnimatePresence>
    </>
  )
}
function Inspector({ row }: { row: Branch }) {
  const animate = useMotionEnabled()
  return (
    <motion.div
      className="ev-detail"
      key={row.key}
      role="region"
      aria-label="关联依据"
      tabIndex={0}
      initial={animate ? { opacity: 0.5, y: 4 } : false}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: animate ? 0.15 : 0, ease: easing }}
    >
      <div className="row gap-2 flex-wrap">
        <Pill tone="brand">{row.type}</Pill>
        <strong className="break">{row.name}</strong>
        {row.size > 0 && <span className="muted">{bytes(row.size)}</span>}
      </div>
      {row.path && <p className="break data-type">{row.path}</p>}
      {row.reason && <p className="break">{row.reason}</p>}
      {row.guard && (
        <div className="row gap-2 warn-text text-xs mt-2">
          <ShieldCheck size={15} className="shrink-0" />
          <span className="break">{row.guard}</span>
        </div>
      )}
      {row.links.length > 0 && <ProofLines links={row.links} />}
    </motion.div>
  )
}
function Diagram({
  hub,
  groups,
  current,
  select,
}: {
  hub: string
  groups: [string, Branch[]][]
  current: string
  select: (x: string) => void
}) {
  const arr = groups
  const animate = useMotionEnabled()
  return (
    <div className="ev-tree">
      <div className="ev-hub">
        <Network size={23} />
        <strong className="break" title={hub}>
          {hub}
        </strong>
        <small>按关系展开</small>
      </div>
      <div className="ev-wires" aria-hidden="true">
        <svg viewBox="0 0 100 100" preserveAspectRatio="none">
          {arr.map(([name], n) => (
            <motion.path
              key={name}
              d={`M 0 50 C 46 50 52 ${((n + 0.5) * 100) / arr.length} 100 ${((n + 0.5) * 100) / arr.length}`}
              fill="none"
              stroke={current === name ? 'var(--brand)' : 'var(--strong-line)'}
              strokeWidth={current === name ? 2.5 : 1.35}
              vectorEffect="non-scaling-stroke"
              initial={animate ? { pathLength: 0 } : false}
              animate={{ pathLength: 1 }}
              transition={animate ? { duration: 0.29, delay: n * 0.025, ease: easing } : { duration: 0 }}
            />
          ))}
        </svg>
      </div>
      <div className="ev-twigs" role="group" aria-label="按关系筛选">
        {arr.map(([name, rs]) => (
          <button
            key={name}
            title={current === name ? '再次选择以查看全部类型' : name}
            aria-pressed={current === name}
            onClick={() => select(current === name ? '' : name)}
          >
            <Layers3 size={14} />
            <span className="ellipsis">{name}</span>
            <b>{rs.length}</b>
          </button>
        ))}
      </div>
    </div>
  )
}
function Impact({
  data,
  rows,
  open,
  ids,
  select,
}: {
  data: Plan
  rows: Branch[]
  open: (r: Branch) => void
  ids: Set<string>
  select: (ids: Set<string>) => void
}) {
  const affected = useMemo(() => impacts(data, ids, undefined, rows), [data, ids, rows])
  const selected = relatedRows(rows, ids)
  const [lim, more] = useState(16)
  return (
    <>
      {data.apps.length > 1 && (
        <>
          <p className="muted text-xs mb-2">切换软件可比较影响。此处只模拟，不改变原来的批量选择。</p>
          <div className="ev-switches">
            {data.apps.map((a) => (
              <button
                key={a.id}
                aria-pressed={ids.has(a.id)}
                onClick={() => {
                  const next = new Set(ids)
                  if (next.has(a.id)) next.delete(a.id)
                  else next.add(a.id)
                  select(next)
                }}
              >
                {ids.has(a.id) ? <Check size={14} /> : <Box size={14} />}
                <span className="break">{a.name}</span>
              </button>
            ))}
          </div>
        </>
      )}
      <div className="ev-metrics num" aria-live="polite">
        <span>
          <b>{ids.size} 款</b>参与比较
        </span>
        <span>
          <b>{affected.length} 处</b>相关引用
        </span>
        <span>
          <b>{selected.filter((r) => r.guard).length} 项</b>受保护
        </span>
        <span>
          <b>{bytes(selected.filter((r) => !r.guard && !r.links.length).reduce((t, r) => t + r.size, 0))}</b>
          非共用候选
        </span>
      </div>
      <Note>
        仅计算已查到的关联。原厂卸载器可能另行更改文件。候选容量不等于实际释放空间，重要资料请先备份。
      </Note>
      {!affected.length ? (
        <Empty
          icon={ScanEye}
          title={ids.size ? '暂未查到其他使用者' : '选择至少一款软件'}
          hint="未找到引用无法证明独占。可在图谱里逐项复核。"
        />
      ) : (
        affected.slice(0, lim).map((a, i) => (
          <div key={i} className="ev-affect">
            <div className="row gap-2 flex-wrap">
              <Pill tone={a.kind === '批次内共用' ? 'brand' : 'warn'}>{a.kind}</Pill>
              <strong className="break">{a.name}</strong>
            </div>
            <p>
              {a.reason}{' '}
              {a.kind === '系统关联' ? '原厂操作不在撤回范围内。' : '轻卸仅能还原已备份或隔离的项目。'}
            </p>
            {a.rows.map((r) => (
              <button key={r.key} onClick={() => open(r)}>
                <span className="break">{r.path}</span>
                <ArrowRight size={15} />
              </button>
            ))}
          </div>
        ))
      )}
      {lim < affected.length && (
        <Button variant="ghost" onClick={() => more(lim + 24)}>
          展开更多关联
        </Button>
      )}
    </>
  )
}

function Connections({
  data,
  hit,
  close,
  impact = false,
}: {
  data?: Plan
  hit?: Lookup
  close: () => void
  impact?: boolean
}) {
  const rows = useMemo(() => (data ? branches(data) : hit ? lookupRows(hit) : []), [data, hit])
  const [tab, change] = useState(impact ? '影响分析' : '关联图谱')
  const bar = useRef<HTMLDivElement>(null)
  const jump = useRef(false)
  useLayoutEffect(() => {
    const body = bar.current?.closest('.modal-body')
    if (!body) return
    body.scrollTop = 0
    if (!jump.current) return
    jump.current = false
    const match = body.querySelector<HTMLButtonElement>('.ev-resources button[aria-pressed=true]')
    match?.focus({ preventScroll: true })
    match?.scrollIntoView({ block: 'nearest' })
  }, [tab])
  const [simulated, simulate] = useState(() => new Set(data?.apps.map((a) => a.id)))
  const [guard, restrict] = useState('')
  const [stamp] = useState(() => data?.created || Date.now())
  const [focus, pick] = useState(''),
    [type, select] = useState(''),
    [query, search] = useState(''),
    [page, flip] = useState(0)
  const hub =
    data?.apps
      .map((a) => a.name)
      .slice(0, 3)
      .join('、') || leaf(hit?.path || '')
  const groups = useMemo(() => {
    const all = new Map<string, Branch[]>()
    for (const r of rows) {
      const category = groupFor(r),
        list = all.get(category)
      if (list) list.push(r)
      else all.set(category, [r])
    }
    return [...all.entries()]
  }, [rows])
  const visible = rows.filter(
    (r) =>
      (!guard ||
        (guard === '共用'
          ? shared(r)
          : guard === '保护'
            ? !!r.guard
            : !r.links.length ||
              r.links.every((l) => ['candidate', 'history', 'opener', 'declaration'].includes(l.level)))) &&
      (!type || groupFor(r) === type) &&
      (!query ||
        [r.path, r.name, r.appName, r.type, r.guard, r.reason, ...r.links.map((l) => l.name + l.source)]
          .join(' ')
          .toLowerCase()
          .includes(query.toLowerCase())),
  )
  const size = 8,
    chunk = visible.slice(page * size, (page + 1) * size),
    active = chunk.find((r) => r.key === focus) || chunk[0]
  const show = (r: Branch) => {
    jump.current = true
    change('关联列表')
    select('')
    search('')
    restrict('')
    flip(Math.max(0, Math.floor(rows.findIndex((b) => b.key === r.key) / size)))
    pick(r.key)
  }
  const clearFilters = () => {
    select('')
    restrict('')
    search('')
    pick('')
    flip(0)
    bar.current?.closest('.modal-body')?.querySelector<HTMLInputElement>('.searchbox input')?.focus()
  }
  const options: [string, string][] = [
    ['关联图谱', '关联图谱'],
    ['关联列表', '关联列表'],
  ]
  if (data) options.push(['影响分析', '影响分析'])
  return (
    <Modal
      title={
        <>
          <Network size={19} /> {data ? '软件关联图谱' : '文件关联图谱'}
          <Pill tone="brand">只读</Pill>
        </>
      }
      subtitle={
        <span className="ellipsis block" title={hub}>
          {hub} · 已核对 {rows.length} 条记录
        </span>
      }
      close={close}
      wide
      className="ev-modal"
    >
      <div className="ev-bar" ref={bar}>
        <Tabs mini value={tab} change={change} options={options} />
        <small className="muted row gap-1">
          <Clock3 size={13} />
          {new Date(stamp).toLocaleString()}
        </small>
      </div>
      {(data?.warnings || hit?.warnings || []).map((w, i) => (
        <p key={i} className="warn-text text-xs my-2 break">
          {w}
        </p>
      ))}
      {tab === '影响分析' && data ? (
        <div className="ev-impact">
          <Impact data={data} rows={rows} open={show} ids={simulated} select={simulate} />
        </div>
      ) : rows.length ? (
        <div key={tab} className={'ev-body ' + (tab === '关联列表' ? 'ev-list' : '')}>
          {tab === '关联图谱' && (
            <Diagram
              hub={hub}
              groups={groups}
              current={type}
              select={(t) => {
                select(t)
                flip(0)
                pick('')
              }}
            />
          )}
          <section className="min-w-0">
            <div className="row gap-2 ev-query">
              <select
                className="ev-select"
                aria-label="按关系类型筛选"
                value={type}
                onChange={(e) => {
                  select(e.target.value)
                  flip(0)
                }}
              >
                <option value="">全部类型</option>
                {groups.map(([name, rs]) => (
                  <option key={name} value={name}>
                    {name} · {rs.length}
                  </option>
                ))}
              </select>
              <SearchField
                value={query}
                onChange={(value) => {
                  search(value)
                  flip(0)
                }}
                placeholder="查路径、使用者或依据"
              />
            </div>
            <div className="ev-filters">
              {['', '共用', '保护', '待核对'].map((g) => (
                <button
                  key={g}
                  aria-pressed={g === guard}
                  onClick={() => {
                    restrict(g)
                    pick('')
                    flip(0)
                  }}
                >
                  {g || '全部'}
                </button>
              ))}
              {tab === '关联图谱' && active && (
                <button
                  className="ev-inspect"
                  onClick={() => {
                    jump.current = true
                    change('关联列表')
                  }}
                >
                  查看依据 <ChevronRight size={13} />
                </button>
              )}
            </div>
            <div className="ev-resources">
              {chunk.map((r) => (
                <button
                  aria-pressed={active?.key === r.key}
                  key={r.key}
                  onClick={() => pick(r.key)}
                  onKeyDown={(event) => {
                    if (event.altKey || event.ctrlKey || !['ArrowUp', 'ArrowDown'].includes(event.key)) return
                    event.preventDefault()
                    const next =
                      event.key === 'ArrowUp'
                        ? event.currentTarget.previousElementSibling
                        : event.currentTarget.nextElementSibling
                    if (next instanceof HTMLButtonElement) {
                      next.focus()
                      next.click()
                    }
                  }}
                  title={r.path}
                >
                  {r.guard ? (
                    <ShieldCheck size={14} className="warn-text" />
                  ) : r.links.length ? (
                    <Share2 size={14} />
                  ) : (
                    <Box size={14} />
                  )}
                  <span className="ellipsis grow">{r.name || r.path}</span>
                  <small>{r.type}</small>
                </button>
              ))}
              {!visible.length && (
                <div className="ev-none">
                  <p className="muted text-sm" role="status">
                    没有匹配的记录
                  </p>
                  <button className="inline-link" onClick={clearFilters}>
                    清除筛选
                  </button>
                </div>
              )}
            </div>
            {visible.length > size && (
              <div className="row gap-2 justify-end muted text-xs mt-1">
                <IconButton label="上一页" disabled={page <= 0} onClick={() => flip(page - 1)}>
                  <ChevronLeft size={15} />
                </IconButton>
                {page + 1} / {Math.ceil(visible.length / size)}
                <IconButton
                  label="下一页"
                  disabled={(page + 1) * size >= visible.length}
                  onClick={() => flip(page + 1)}
                >
                  <ChevronRight size={15} />
                </IconButton>
              </div>
            )}
          </section>
          {active && <Inspector row={active} />}
        </div>
      ) : (
        <Empty
          icon={FileSearch}
          title="没有足够的关联信息"
          hint="目前未能确认使用者。保留原件，在相关磁盘可用时重新核对。"
        />
      )}
    </Modal>
  )
}
export function ImpactButton({ data }: { data: Plan }) {
  const [open, show] = useState(false)
  const groups = useMemo(() => impacts(data, new Set(data.apps.map((a) => a.id))), [data])
  if (!['normal', 'analyse', 'force', 'remains', 'cache'].includes(data.mode)) return null
  return (
    <>
      <button type="button" className="ev-preview" aria-haspopup="dialog" onClick={() => show(true)}>
        <Network size={16} />
        <strong>卸载影响分析</strong>
        <span className="ellipsis grow">
          {groups.length
            ? groups.length +
              ' 处关联 · ' +
              groups
                .slice(0, 3)
                .map((a) => a.name)
                .join('、')
            : '未查到其他使用者 · 查看扫描范围'}
        </span>
        <ChevronRight size={15} />
      </button>
      <AnimatePresence>
        {open && <Connections data={data} close={() => show(false)} impact />}
      </AnimatePresence>
    </>
  )
}
export function LookupProof({ hit }: { hit: Lookup }) {
  const [open, show] = useState(false)
  return (
    <div className="my-3">
      {hit.shortcut && <p className="muted text-xs mb-2 break">快捷方式 · {hit.shortcut}，上方为目标</p>}
      {hit.warnings?.map((w, i) => (
        <p className="warn-text text-xs break" key={i}>
          {w}
        </p>
      ))}
      {!!hit.links?.length && (
        <>
          <button className="ev-preview" aria-haspopup="dialog" onClick={() => show(true)}>
            <Network size={16} />
            文件关联图谱 · {hit.links.length} 条依据
            <ChevronRight size={15} />
          </button>
          <ProofLines links={hit.links.filter((l) => l.level !== 'candidate' || !l.app)} />
        </>
      )}
      <AnimatePresence>{open && <Connections hit={hit} close={() => show(false)} />}</AnimatePresence>
    </div>
  )
}
