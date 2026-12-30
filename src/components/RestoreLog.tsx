import { useMemo, useState } from 'react'
import { ChevronRight, FolderOpen, History, RotateCcw } from 'lucide-react'
import { Button, Checkbox, Empty, IconButton, Modal, Note, Pill, SearchField, VirtualList } from './common'
import { ask, bump, reveal, run, showOutcome } from '@/lib/state'
import { cn, dateTime, matches } from '@/lib/utils'
import { toggleSet, type Review } from '@/lib/transfer'
import type { Outcome } from '@/lib/types'

type RecordLine = {
  id: string
  row: string
  name: string
  time: number
  path: string
  backup: string
  state: 'pending' | 'ok' | 'undone' | 'failed'
  message: string
}
const labels = { pending: '需复核', ok: '已写入', undone: '已撤回', failed: '失败' }
function RecordState({ state }: { state: RecordLine['state'] }) {
  return (
    <Pill tone={state === 'ok' ? 'good' : state === 'undone' ? '' : state === 'failed' ? 'err' : 'warn'}>
      {labels[state]}
    </Pill>
  )
}

export function RestoreLog({ view, refresh }: { view: Review; refresh: () => Promise<void> }) {
  const [records, show] = useState<RecordLine[]>(),
    [chosen, select] = useState(new Set<string>()),
    [detail, inspect] = useState<RecordLine>(),
    [state, setState] = useState(''),
    [q, filter] = useState('')
  function reset() {
    filter('')
    setState('')
  }
  async function open() {
    const rows = await run<RecordLine[]>(
      '读取这份备份在本机的恢复记录',
      { op: 'transferProgress', id: view.id },
      false,
    )
    if (rows) {
      select(new Set())
      reset()
      show(rows)
    }
  }
  const counts = useMemo(() => {
    const counts = { pending: 0, ok: 0, undone: 0, failed: 0 }
    for (const e of records || []) counts[e.state]++
    return counts
  }, [records])
  const shown = useMemo(
    () =>
      (records || []).filter(
        (e) =>
          (!state || e.state === state) &&
          (!q.trim() || matches(q, e.name, e.path, e.backup, labels[e.state], e.message)),
      ),
    [records, q, state],
  )
  const selectable = useMemo(
    () => shown.filter((e) => e.state === 'ok' || e.state === 'pending').map((e) => e.id),
    [shown],
  )
  const visibleCount = useMemo(
    () => (chosen.size ? selectable.reduce((n, id) => n + Number(chosen.has(id)), 0) : 0),
    [chosen, selectable],
  )
  const hidden = chosen.size - visibleCount
  const overLimit = chosen.size > 100_000
  const undo = async () => {
    if (
      !chosen.size ||
      overLimit ||
      !(await ask(
        '撤回选中的迁入资料？',
        '核对 ' +
          chosen.size +
          ' 条记录' +
          (hidden ? '，包括筛选外的 ' + hidden + ' 条' : '') +
          '。改过的内容保留，替换过的旧版放回原位。迁入的文件另存为同目录下的 .azundo 副本，新增的登记移入恢复中心。',
        '确认撤回',
        true,
      ))
    )
      return
    const list = await run<Outcome[]>('核对资料变动并撤回', {
      op: 'transferUndo',
      id: view.id,
      ids: [...chosen],
    })
    if (list) {
      show(undefined)
      bump()
      await refresh()
      showOutcome(
        '迁入资料撤回结果',
        list,
        '已核对 ' + list.length + ' / ' + chosen.size + ' 条。保留了迁移包，未修改后来生成的内容。',
      )
    }
  }
  return (
    <>
      <IconButton label="本机恢复记录与撤回" aria-haspopup="dialog" onClick={open}>
        <History size={17} />
      </IconButton>
      {records && (
        <Modal
          wide
          className="az-rules az-log recovery-log"
          title="本机恢复记录与撤回"
          subtitle={'仅显示这份备份在本机留下的写入记录 · ' + records.length + ' 条'}
          close={() => show(undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => show(undefined)}>
                关闭记录
              </Button>
              <div className="spacer" />
              {!!chosen.size && (
                <Button variant="ghost" onClick={() => select(new Set())}>
                  取消选择
                </Button>
              )}
              {overLimit && <span className="warn-text">每次最多撤回十万条，请分批选择</span>}
              <Button variant="outline" disabled={!chosen.size || overLimit} onClick={undo}>
                <RotateCcw />
                撤回所选 · {chosen.size}
              </Button>
            </>
          }
        >
          <Note tone={counts.pending ? 'warn' : ''}>
            {!!counts.pending && <strong>有 {counts.pending} 条需复核。</strong>}
            只撤回内容和身份都未改变的文件。原本就相同的内容不会登记为写入。中断后可核对“需复核”项，原位置已经变化时会保留现状。
          </Note>
          <div className="azt-bulk">
            <Checkbox
              aria-label="选择筛选内可撤回记录"
              checked={visibleCount ? (visibleCount === selectable.length ? true : 'indeterminate') : false}
              disabled={!selectable.length}
              onCheckedChange={() => select(toggleSet(chosen, selectable))}
            />
            <SearchField placeholder="搜索名称、路径或状态" value={q} onChange={filter} />
            <select aria-label="筛选恢复状态" value={state} onChange={(e) => setState(e.target.value)}>
              <option value="">全部状态</option>
              {Object.entries(counts).map(([key, count]) => (
                <option key={key} value={key} disabled={!count}>
                  {labels[key as RecordLine['state']]} · {count}
                </option>
              ))}
            </select>
            {hidden > 0 && (
              <button className="azt-omitted" onClick={reset} title="清除筛选，显示全部记录">
                筛选外已选 {hidden}
              </button>
            )}
            <span role="status" className="num">
              可选 {selectable.length} / {shown.length} 条
            </span>
          </div>
          {shown.length ? (
            <VirtualList
              items={shown}
              height={81}
              reset={state + ':' + q}
              itemKey={(r) => r.id}
              render={(r) => (
                <div className={cn('azt-row', chosen.has(r.id) && 'is-picked')}>
                  <Checkbox
                    disabled={r.state !== 'ok' && r.state !== 'pending'}
                    checked={chosen.has(r.id)}
                    aria-label={'撤回 ' + r.name}
                    onCheckedChange={() => select(toggleSet(chosen, [r.id]))}
                  />
                  <button
                    className="azt-text"
                    onClick={() => inspect(r)}
                    aria-haspopup="dialog"
                    aria-label={'查看记录 ' + r.name}
                    aria-description={labels[r.state] + ' · ' + dateTime(r.time, true) + ' · ' + r.path}
                  >
                    <span className="row gap-2">
                      <strong className="ellipsis">{r.name}</strong>
                      <RecordState state={r.state} />
                      <small className="num">{dateTime(r.time, true)}</small>
                      <ChevronRight size={15} />
                    </span>
                    <span className="ellipsis" title={r.path}>
                      {r.path}
                    </span>
                    <span className="ellipsis" title={r.message || r.backup}>
                      {r.message || r.backup || '写入记录未结束，请复核'}
                    </span>
                  </button>
                  {!r.path.startsWith('HKCU\\') && r.path && (
                    <IconButton label={'查看位置 ' + r.name} onClick={() => reveal(r.path, true)}>
                      <FolderOpen size={15} />
                    </IconButton>
                  )}
                </div>
              )}
            />
          ) : (
            <Empty
              title="没有匹配的恢复记录"
              hint={q || state ? undefined : '原有资料不变、仅打开备份或首次迁入时，可能没有记录。'}
            >
              {(q || state) && (
                <Button variant="outline" size="sm" onClick={reset}>
                  显示全部记录
                </Button>
              )}
            </Empty>
          )}
        </Modal>
      )}
      {detail && (
        <Modal
          className="recovery-record"
          title="迁入记录"
          subtitle={dateTime(detail.time, true)}
          close={() => inspect(undefined)}
        >
          <div className="recovery-identity">
            <strong className="grow break">{detail.name}</strong>
            <RecordState state={detail.state} />
          </div>
          <div className="kv-list">
            <div>
              <small>写入位置</small>
              <div className="break">{detail.path || '—'}</div>
            </div>
            {detail.backup && (
              <div>
                <small>旧版位置</small>
                <div className="break">{detail.backup}</div>
              </div>
            )}
          </div>
          <Note tone={detail.state === 'failed' ? 'err' : detail.state === 'pending' ? 'warn' : ''}>
            <span className="break">
              {detail.message ||
                (detail.state === 'pending' ? '写入记录未结束，请复核。' : labels[detail.state])}
            </span>
          </Note>
        </Modal>
      )}
    </>
  )
}
