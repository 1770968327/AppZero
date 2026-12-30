import { useEffect, useState } from 'react'
import {
  Database,
  Sparkles,
  Copy,
  FolderOpen,
  MonitorOff,
  RefreshCw,
  ScanSearch,
  ShieldCheck,
  Activity,
  FileSearch,
  AlertCircle,
} from 'lucide-react'
import { Button, Empty, Loading, Modal, Note, Pill } from './common'
import { ask, registration, copyText, reveal, run, safe, toast, useAZ } from '@/lib/state'
import { bytes, itemLabels } from '@/lib/utils'
import type { Item, Plan, Outcome } from '@/lib/types'

type Process = {
  id: string
  name: string
  pid: number
  path: string
  app: string
  reason: string
  blocked: string
  window: string
}
type Usage = { processes: Process[]; sampled: number; limited: boolean; notice: string }

export function useProcesses(p: Plan) {
  const [status, update] = useState<Usage | null>()
  useEffect(() => {
    let live = true
    update(undefined)
    safe<Usage>({ op: 'running', id: p.id }).then((v) => {
      // A manual file scan may have already supplied a more complete result.
      if (live) update((current) => current ?? v ?? null)
    })
    return () => {
      live = false
    }
  }, [p.id])
  return { status, update }
}
export function ProcessDialog({
  p,
  status,
  update,
  close,
}: {
  p: Plan
  status?: Usage | null
  update: (d: Usage) => void
  close: () => void
}) {
  const [checked, mark] = useState(false)
  const inspect = async () => {
    const v = await run<Usage>('检查文件占用', { op: 'running', id: p.id, flag: true })
    if (v) {
      update(v)
      mark(true)
    }
  }
  const exit = async (r: Process) => {
    if (
      !(await ask(
        '请求 ' + r.name + ' 退出？',
        <>
          <p>请先保存工作。将向该进程的可见主窗口发送关闭请求，软件仍可询问是否保存文件或取消退出。</p>
          <div className="confirm-list">
            {r.path}
            <br />
            PID {r.pid}
          </div>
        </>,
        '请求退出',
      ))
    )
      return
    const result = await run<Outcome>(
      '核对进程与软件归属',
      { op: 'requestClose', id: p.id, extra: r.id },
      false,
    )
    if (result) toast(result.message, !result.ok)
  }
  return (
    <Modal
      className="process-view"
      title={
        <>
          <Activity size={19} className="brand-text" />
          运行程序与文件占用
          {status && (
            <Pill tone={status.processes.length ? 'warn' : ''}>{status.processes.length} 个进程</Pill>
          )}
        </>
      }
      close={close}
      footer={
        <>
          <Button variant="outline" onClick={inspect}>
            {checked ? <RefreshCw /> : <ScanSearch />}
            {checked ? '重新检查' : '检查文件占用'}
          </Button>
          <Button onClick={close}>回到预演</Button>
        </>
      }
    >
      {status && (
        <Note tone={status.notice || status.limited ? 'warn' : ''}>
          {status.notice ||
            (checked
              ? '已向 Windows 查询 ' + status.sampled + ' 个候选文件。结果反映当前占用，无法覆盖全部文件。'
              : '已按进程路径匹配软件。可进一步抽查正在使用候选文件的其他程序和服务。')}
        </Note>
      )}
      {status === undefined ? (
        <Loading text="正在核对进程路径…" />
      ) : status === null ? (
        <Empty icon={AlertCircle} title="暂时无法读取进程" hint="可点击“检查文件占用”重试。" />
      ) : status.processes.length === 0 ? (
        <Empty icon={ShieldCheck} title="暂未发现关联进程" hint="退出应用后仍可能有后台服务写入文件。" />
      ) : (
        <div className="process-list">
          {status.processes.map((r) => (
            <div className="process-row" key={r.id}>
              <div className="bar">
                <strong className="break">{r.name}</strong>
                <Pill>PID {r.pid}</Pill>
              </div>
              {r.window && (
                <p className="ellipsis" title={r.window}>
                  {r.window}
                </p>
              )}
              <p className="muted break">{r.path}</p>
              <div className="bar mt-2">
                <span className="text-xs muted break">
                  {r.reason}
                  {r.blocked && <span className="warn-text"> · {r.blocked}</span>}
                </span>
                {!r.blocked && (
                  <Button size="sm" variant="outline" aria-haspopup="dialog" onClick={() => exit(r)}>
                    <MonitorOff />
                    请求退出
                  </Button>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </Modal>
  )
}

export function Evidence({ item: i, close }: { item: Item; close: () => void }) {
  const prefs = useAZ((s) => s.settings),
    plan = useAZ((s) => s.plan)
  const [answer, read] = useState(''),
    [busy, wait] = useState(false)
  const explain = async () => {
    if (!prefs.ai || !prefs.model || !plan) return
    wait(true)
    const text = await safe<string>({ op: 'explain', id: plan.id, extra: i.id, name: prefs.model })
    if (text) read(text)
    wait(false)
  }
  const fields = [
    ['软件', i.appName],
    ['项目类型', itemLabels[i.kind] || i.kind],
    ['完整位置', i.path],
    ['关联依据', i.reason],
    ['保护状态', i.blocked || '未命中保护规则，执行前将重新检查'],
    ['备份方式', i.canCopy ? '支持单独备份或在隔离时保存' : '不提供单独复制'],
    [
      '内容',
      i.registry
        ? i.files + ' 个键和值'
        : i.files + ' 个文件 · 实际占用 ' + bytes(i.bytes) + ' · 逻辑大小 ' + bytes(i.logical),
    ],
    ...(i.cacheBytes > 0 ? [['缓存与日志', bytes(i.cacheBytes)]] : []),
    ...(i.privateBytes > 0 ? [['个人文件', bytes(i.privateBytes)]] : []),
  ]
  return (
    <Modal
      className="evidence-view"
      title={
        <>
          <FileSearch size={19} className="brand-text" />
          项目依据与影响{i.blocked && <Pill tone="warn">已保护</Pill>}
        </>
      }
      close={close}
      footer={
        <>
          <Button variant="ghost" onClick={() => copyText(i.path)}>
            <Copy />
            复制路径
          </Button>
          {i.registry && plan && ['entry', 'appPath', 'registry', 'setting'].includes(i.kind) && (
            <Button variant="outline" aria-haspopup="dialog" onClick={() => registration(plan.id, i.id)}>
              <Database />
              查看键值
            </Button>
          )}
          {!i.registry && (
            <Button variant="outline" onClick={() => reveal(i.path, true)}>
              <FolderOpen />
              定位
            </Button>
          )}
          <Button onClick={close}>回到预演</Button>
        </>
      }
    >
      <div className="kv-list">
        {fields.map(([s, v]) => (
          <div
            key={s}
            data-reason={s === '关联依据' || undefined}
            data-protected={(s === '保护状态' && !!i.blocked) || undefined}
          >
            <small>{s}</small>
            <div className="break">{v}</div>
          </div>
        ))}
      </div>
      {prefs.ai && prefs.model && (
        <div className="mt-3 mb-3">
          {answer ? (
            <div className="ai-answer break" role="status">
              <strong>本机模型说明 · 仅供参考</strong>
              <p>{answer}</p>
            </div>
          ) : (
            <Button size="sm" disabled={busy} variant="outline" onClick={explain}>
              <Sparkles />
              {busy ? '正在分析' : '解释这一项的归属'}
            </Button>
          )}
        </div>
      )}
      <Note tone={i.blocked ? 'warn' : ''}>
        {i.blocked
          ? '此项不会进入隔离操作。可备份的个人数据仍需手动选择。'
          : '其他软件可能保存了无法从清单获知的引用。确认归属前请保留原件。'}
      </Note>
    </Modal>
  )
}
