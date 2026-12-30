import { useState, useMemo, useEffect } from 'react'
import { Clapperboard, ChartPie, ChevronRight, CircleAlert, HardDrive, RefreshCw, Trash2 } from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Glyph,
  Header,
  IconButton,
  Loading,
  Pill,
  SearchField,
  VirtualList,
} from '@/components/common'
import { go, plan, run, set, useAZ, safe, toast } from '@/lib/state'
import { bytes, cn, grouped, matches, searchTerms, sum, kindText, dateTime, locked } from '@/lib/utils'
import type { Plan, SystemInfo, Disk, Item } from '@/lib/types'

const names = new Intl.Collator('zh')

function DiskCard({ disk: d, selected, tap }: { disk: Disk; selected: boolean; tap: () => void }) {
  const pc = d.total ? Math.max(0, Math.min(100, 100 - (100 * d.free) / d.total)) : 0
  const free = d.total ? '可用 ' + bytes(d.free) + ' / ' + bytes(d.total) : '容量未知'
  return (
    <button
      className={cn('disk-card', selected && 'selected')}
      aria-pressed={selected}
      title={d.root + ' · ' + free + (selected ? ' · 点击取消筛选' : ' · 按安装位置筛选')}
      onClick={tap}
    >
      <div className="bar">
        <span className="row gap-2">
          <HardDrive size={17} />
          <b>{d.root.slice(0, 2)}</b>
          <small className="muted">{d.external ? '可移动' : '本地磁盘'}</small>
        </span>
        <b className={cn('num row gap-1', pc >= 90 && 'warn-text')}>
          {pc >= 90 && <CircleAlert size={14} aria-label="空间不足" />}
          {d.total ? Math.round(pc) + '%' : '—'}
        </b>
      </div>
      <div className="disk-track">
        <div style={{ transform: `translateX(${pc - 100}%)` }} className={pc >= 90 ? 'low' : ''} />
      </div>
      <span className="num muted text-xs">{free}</span>
    </button>
  )
}

function breakdown(items: Item[]) {
  const roots = items.filter((i) => !i.registry && !i.nested)
  const total = sum(roots, (i) => i.accounted)
  const cache = sum(roots, (i) => i.accountedCache)
  const program = sum(
    roots.filter((i) => i.kind === 'install' || i.kind === 'portable'),
    (i) => Math.max(0, i.accounted - i.accountedCache - i.accountedPrivate),
  )
  const user = Math.max(0, total - cache - program)
  return { program, cache, user, total }
}

function Measurement({ data: p }: { data: Plan }) {
  const b = breakdown(p.items)
  const available = p.apps.filter((a) => !locked(a)).map((a) => a.id)
  const reclaim = sum(
    p.items.filter((i) => i.kind === 'cache' && !i.blocked),
    (i) => i.bytes,
  )
  const parts = [
    ['程序文件', b.program, 'var(--action)'],
    ['应用与用户数据', b.user, 'var(--space-user)'],
    ['缓存与日志', b.cache, 'var(--space-cache)'],
  ] as const
  return (
    <div className="measurement">
      <div className="bar">
        <div className="grow min-w-0">
          <div className="row gap-2">
            <h3 className="ellipsis" title={p.apps[0].name}>
              {p.apps[0].name}
              {p.apps.length > 1 ? ' 等 ' + p.apps.length + ' 款' : ''}
            </h3>
            <Pill tone={p.skipped ? 'warn' : 'good'}>{p.skipped ? '部分实测' : '实测'}</Pill>
          </div>
          <p className="muted text-xs mt-1">
            {dateTime(p.created)} · 关联占用 <b className="num">{bytes(b.total)}</b>
            {p.skipped ? ' · 有 ' + p.skipped + ' 处未能完整读取' : ''}
          </p>
        </div>
        <div className="row gap-2">
          <Button
            variant="outline"
            size="sm"
            onClick={() =>
              Date.now() - p.created > 29 * 60000
                ? plan(
                    p.apps.map((a) => a.id),
                    'analyse',
                  )
                : set({ plan: p })
            }
          >
            查看明细
          </Button>
          <Button
            size="sm"
            disabled={!available.length}
            title={'隔离后永久清除预计可回收 ' + bytes(reclaim)}
            onClick={() => plan(available, 'cache')}
          >
            <Trash2 />
            预演清缓存
          </Button>
        </div>
      </div>
      <div className="break-bar">
        {parts.map(
          ([s, value, col]) =>
            value > 0 && (
              <div
                title={s + ' · ' + bytes(value) + ' · ' + ((value / b.total) * 100).toFixed(1) + '%'}
                key={s}
                style={{ background: col, flexGrow: value }}
              />
            ),
        )}
      </div>
      <div className="break-labels">
        {parts.map(([s, value, col]) => (
          <span className="row gap-1.5" key={s}>
            <i style={{ background: col }} />
            {s}
            <b className="num">{bytes(value)}</b>
          </span>
        ))}
      </div>
    </div>
  )
}

export default function Space() {
  const info = useAZ((s) => s.info),
    apps = useAZ((s) => s.apps),
    loading = useAZ((s) => s.loading),
    data = useAZ((s) => s.measured)
  const [q, search] = useState(''),
    [drive, select] = useState(''),
    [ids, check] = useState<string[]>([])
  const revision = useAZ((s) => s.revision)
  const [cache, rank] = useState<Plan>()
  useEffect(() => {
    rank(undefined)
  }, [revision, drive])
  const cached = useMemo(() => {
    const totals = new Map<string, number>()
    if (cache) {
      for (const a of cache.apps) totals.set(a.id, 0)
      for (const i of cache.items)
        if (i.kind === 'cache' && !i.blocked && !i.nested)
          totals.set(i.appId, (totals.get(i.appId) || 0) + i.bytes)
    }
    return totals
  }, [cache])
  const used = useMemo(() => {
    const totals = new Map<string, number>()
    for (const i of data?.items || [])
      if (!i.nested && !i.registry) totals.set(i.appId, (totals.get(i.appId) || 0) + i.accounted)
    return totals
  }, [data])
  const values = cache ? cached : used
  const ordered = useMemo(() => {
    const prefix = drive.toLowerCase()
    return apps
      .filter((a) => !grouped(a) && (!prefix || a.location.toLowerCase().startsWith(prefix)))
      .sort(
        (a, b) =>
          (values.get(b.id) ?? (cache ? -1 : b.bytes)) - (values.get(a.id) ?? (cache ? -1 : a.bytes)) ||
          names.compare(a.name, b.name),
      )
  }, [apps, drive, values, cache])
  const list = useMemo(() => {
    const terms = searchTerms(q)
    return terms.length ? ordered.filter((a) => matches(terms, a.name, a.publisher, a.location)) : ordered
  }, [ordered, q])
  const selectedIds = useMemo(() => new Set(ids), [ids])
  const selected = useMemo(
    () => (selectedIds.size ? list.filter((a) => selectedIds.has(a.id)) : []),
    [list, selectedIds],
  )
  // The size ranking is descending, even when filtering by name.
  const top = list[0]
  const max = top ? Math.max(1, values.get(top.id) ?? (cache ? 0 : top.bytes)) : 1
  const rankCache = async () => {
    if (cache) {
      rank(undefined)
      return
    }
    const targets = (selected.length ? selected : list).filter((a) => !locked(a))
    if (!targets.length) {
      toast('当前筛选中没有可以检查的应用')
      return
    }
    if (targets.length > 500) {
      toast('单次最多盘点 500 款，请先筛选或按磁盘分组')
      return
    }
    const result = await run<Plan>('盘点可隔离缓存', {
      op: 'plan',
      ids: targets.map((a) => a.id),
      mode: 'cache',
    })
    if (result) {
      rank(result)
      check([])
    }
  }
  const toggle = (id: string) => check((s) => (s.includes(id) ? s.filter((i) => i !== id) : [...s, id]))
  const inspect = async (targets: string[]) => {
    if (!targets.length) return
    const p = await run<Plan>('统计文件实际分配空间', { op: 'plan', ids: targets, mode: 'analyse' })
    if (p) {
      rank(undefined)
      set({ measured: p })
      check([])
    }
  }
  const disks = info?.disks || []
  return (
    <>
      <Header
        title="空间分析"
        subtitle={
          cache ? '按可隔离缓存排序 · 已检查 ' + cache.apps.length + ' 款' : '按占用排序，选中后实测文件大小'
        }
        actions={
          <>
            <IconButton label="视频占用与重复文件" onClick={() => go('videos', 'space')}>
              <Clapperboard size={17} />
            </IconButton>
            <IconButton
              label="刷新磁盘信息"
              onClick={async () => {
                const v = await safe<SystemInfo>({ op: 'info' })
                if (v) {
                  set({ info: v })
                  toast('已更新磁盘信息')
                }
              }}
            >
              <RefreshCw size={16} />
            </IconButton>
            <Button
              variant={cache ? 'secondary' : 'outline'}
              disabled={!list.length && !cache}
              onClick={rankCache}
            >
              {cache ? <RefreshCw /> : <Trash2 />}
              {cache ? '退出盘点' : '盘点缓存'}
            </Button>
            <Button
              onClick={() =>
                inspect(selected.length ? selected.map((a) => a.id) : list.slice(0, 5).map((a) => a.id))
              }
              disabled={!list.length}
            >
              <ChartPie />
              {selected.length
                ? '实测所选 ' + selected.length + ' 款'
                : '实测前 ' + Math.min(5, list.length) + ' 款'}
            </Button>
          </>
        }
      />
      {disks.length > 0 && (
        <div className="disk-strip">
          {disks.map((d) => (
            <DiskCard
              key={d.root}
              disk={d}
              selected={drive === d.root}
              tap={() => {
                select(drive === d.root ? '' : d.root)
                check([])
              }}
            />
          ))}
        </div>
      )}
      {data && !cache && <Measurement key={data.id} data={data} />}
      {cache && (
        <div className="cache-inventory row gap-3">
          <Trash2 size={19} />
          <div className="grow min-w-0">
            <strong>
              可隔离缓存 <b className="num">{bytes(sum(list, (a) => cached.get(a.id) || 0))}</b>
            </strong>
            <p className="muted">
              同盘隔离不释放空间。
              {cache.skipped ? cache.skipped + ' 处读取不完整，已排除。' : '永久清除前支持还原。'}
            </p>
          </div>
          <Button
            size="sm"
            disabled={!(selected.length ? selected : list).some((a) => !!cached.get(a.id))}
            onClick={() =>
              plan(
                (selected.length ? selected : list).filter((a) => !!cached.get(a.id)).map((a) => a.id),
                'cache',
              )
            }
          >
            预演清缓存
          </Button>
        </div>
      )}
      <div className="bar tool-tabs">
        <div className="row gap-2">
          <h3>{drive ? drive.slice(0, 2) + ' 盘' : '所有磁盘'}</h3>
          <Pill>{list.length} 款</Pill>
          {drive && (
            <button className="inline-link" onClick={() => select('')}>
              清除筛选
            </button>
          )}
        </div>
        <SearchField
          placeholder="筛选软件或路径"
          value={q}
          onChange={(v) => {
            search(v)
            check([])
          }}
          hotkey
        />
      </div>
      {loading ? (
        <Loading />
      ) : !list.length ? (
        <Empty title="没有符合条件的软件" />
      ) : (
        <VirtualList
          items={list}
          height={62}
          itemKey={(a) => a.id}
          reset={q + drive + cache?.id + data?.id}
          render={(a) => (
            <div className={cn('tool-row', selectedIds.has(a.id) && 'is-picked')}>
              <Checkbox
                aria-label={'选择 ' + a.name}
                checked={selectedIds.has(a.id)}
                onCheckedChange={() => toggle(a.id)}
              />
              <Glyph app={a} size={32} />
              <button
                className="text-left min-w-0 grow"
                aria-pressed={selectedIds.has(a.id)}
                onClick={() => toggle(a.id)}
              >
                <strong className="ellipsis block">{a.name}</strong>
                <p title={a.location} className="ellipsis">
                  {a.location || kindText[a.kind]}
                </p>
              </button>
              <div className="space-scale">
                <div>
                  <i
                    style={{
                      transform: `translate3d(${((values.get(a.id) ?? (cache ? 0 : a.bytes)) / max) * 100 - 100}%,0,0)`,
                    }}
                    className={values.has(a.id) ? 'measured' : ''}
                  />
                </div>
              </div>
              <div className="space-value">
                <b className="num">
                  {cache
                    ? cached.has(a.id)
                      ? bytes(cached.get(a.id)!)
                      : '—'
                    : bytes(used.get(a.id) ?? a.bytes, '未知')}
                </b>
                <small className={values.has(a.id) ? 'good-text' : 'muted'}>
                  {cache ? (cached.has(a.id) ? '可隔离' : '未检查') : used.has(a.id) ? '实测' : '登记值'}
                </small>
              </div>
              <Button variant="ghost" size="sm" onClick={() => inspect([a.id])} aria-label={'实测 ' + a.name}>
                实测
                <ChevronRight />
              </Button>
            </div>
          )}
        />
      )}
      <div className="footline">
        <HardDrive size={14} />
        按安装路径筛选磁盘。实测包含跨盘数据和受保护文件，不能直接视为可释放空间。
      </div>
    </>
  )
}
