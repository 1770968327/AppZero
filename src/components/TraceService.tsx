import { useEffect, useState } from 'react'
import {
  Activity,
  CloudDownload,
  Copy,
  FolderOpen,
  Pause,
  Play,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { Button, Empty, IconButton, Input, Modal, Note, Pill, SearchField, VirtualList } from './common'
import { pick } from '@/lib/api'
import { ask, bump, copyText, fail, run, safe, set, toast, useAZ } from '@/lib/state'
import { bytes, dateTime } from '@/lib/utils'
import type { Trace } from '@/lib/types'

type Status = 'missing' | 'disabled' | 'ready' | 'running' | 'pending' | 'blocked'
type Info = {
  status: { state: Status; path: string; version: string }
  available: boolean
  note: string
  enabled: boolean
  verified: boolean
  bytes: number
  version: string
  hash: string
  lab: boolean
  cache: string
}
const statuses = {
  missing: '未安装',
  ready: '按需启动',
  running: '正在运行',
  disabled: '已停用',
  pending: '等待系统完成',
  blocked: '需要核对',
}
const actions = { install: '安装组件', disable: '停用服务', enable: '重新启用', remove: '卸载服务' }
type Action = keyof typeof actions
const descriptions = {
  install:
    '需要 Windows 管理员批准。将注册为按需启动的 Windows 服务，并在已安装的应用中添加卸载入口。移走便携盘后服务仍留在电脑上。',
  disable: '将服务设为禁用，直到你重新启用。已保存记录保持可用。',
  enable: '恢复为按需启动。仍需主动选择增强跟踪才能记录。',
  remove: '移除服务与启动登记，保留跟踪历史、迁移包与恢复中心。占用中的组件文件可能要重启后才能删除。',
}
export async function enhancement() {
  const info = await safe<Info>({ op: 'addonInfo' })
  if (!info?.available || info.status.state !== 'ready') return ''
  const selected = await ask(
    '本次使用增强跟踪？',
    'Windows 可能要求管理员批准。仅本次启动按需服务，额外记录安装器及子进程涉及的程序名、路径和时间。取消则仍可继续选择普通跟踪。',
    '本次增强',
  )
  return selected ? 'enhanced' : ''
}
export function ServicePanel() {
  const [open, show] = useState(false),
    [data, update] = useState<Info>(),
    [url, input] = useState(''),
    [online, network] = useState(false)
  const active = useAZ((s) => !!s.activeTrace)
  async function load() {
    update(await safe<Info>({ op: 'addonInfo' }))
  }
  useEffect(() => {
    if (open) void load()
  }, [open])
  const status = data?.status.state,
    installed = status === 'ready' || status === 'disabled'
  async function getFile(download = false) {
    try {
      if (
        download &&
        !(await ask(
          '从此地址下载组件？',
          <>
            只连接所填的 HTTPS 地址，不提交跟踪记录。下载后核对本版内置摘要。
            <div className="confirm-list">{url}</div>
          </>,
          '确认下载',
        ))
      )
        return
      const path = download ? url.trim() : await pick('any')
      if (!path) return
      const ok = await run<boolean>(download ? '下载并核对摘要' : '验证离线组件', {
        op: download ? 'addonDownload' : 'addonStage',
        path,
        flag: true,
      })
      if (ok) {
        await load()
        network(false)
        input('')
        toast('已核对组件，尚未安装')
      }
    } catch (e) {
      fail(e)
    }
  }
  async function manage(action: Action) {
    if (
      !data ||
      !(await ask(
        actions[action] + '？',
        <>
          <p>{descriptions[action]}</p>
          <div className="confirm-list">{data.status.path}</div>
        </>,
        actions[action],
        action === 'remove',
      ))
    )
      return
    await run(actions[action], { op: 'addonManage', mode: action, flag: true }, false)
    await load()
    bump()
  }
  return (
    <>
      <Button size="sm" variant="outline" onClick={() => show(true)}>
        <Activity />
        跟踪服务
      </Button>
      {open && (
        <Modal
          title="可选安装跟踪服务"
          subtitle="普通跟踪、卸载和资料迁移无需安装"
          close={() => {
            show(false)
            input('')
            network(false)
          }}
          footer={
            <>
              <IconButton label="刷新组件状态" onClick={load}>
                <RefreshCw size={16} />
              </IconButton>
              <div className="spacer" />
              {!active && data?.available && installed && (
                <>
                  <Button size="sm" variant="ghost" onClick={() => manage('remove')}>
                    <Trash2 />
                    卸载服务
                  </Button>
                  <Button
                    variant="outline"
                    onClick={() => manage(status === 'disabled' ? 'enable' : 'disable')}
                  >
                    {status === 'disabled' ? '重新启用' : '停用服务'}
                  </Button>
                </>
              )}
              {!active &&
                data?.verified &&
                data.enabled &&
                !data.available &&
                (installed || status === 'missing') && (
                  <Button onClick={() => manage('install')}>
                    <ShieldCheck />
                    {installed ? '更新组件' : '安装组件'}
                  </Button>
                )}
              <Button variant="secondary" onClick={() => show(false)}>
                完成
              </Button>
            </>
          }
        >
          {data && status ? (
            <div className="grid gap-4 min-w-0">
              <div className="row gap-2 flex-wrap">
                <Pill
                  tone={data.available && status === 'ready' ? 'good' : status === 'missing' ? '' : 'warn'}
                >
                  {statuses[status]}
                </Pill>
                <strong>AppZero Trace {data.status.version || data.version}</strong>
                {data.lab && <Pill tone="warn">隔离模拟</Pill>}
              </div>
              {data.note && <Note tone="warn">{data.note}</Note>}
              {status === 'pending' && (
                <Note>系统正在处理变更，请稍后刷新。若系统提示重启，请先保存工作。</Note>
              )}
              <Note tone="warn">
                需管理员同意。服务安装在本机，移走便携程序后仍会保留。选择安装包并同意增强跟踪时才运行，结束后停止。跟踪期间会额外使用处理器、内存和磁盘，实际占用尚未测量。
              </Note>
              <div className="text-sm leading-relaxed grid gap-2">
                <p>
                  仅向本机发回安装进程树相关的程序名、路径、变更类型和时间。记录中不保存文件正文与注册表原值。系统服务代办的操作或瞬时事件可能缺失。
                </p>
                <p>
                  每次最多记录 12,000 条增强证据，名称和路径总量约 8 MB
                  为限。历史加密保存在净空数据目录，保留到手动清除。可以暂停增强采集，普通跟踪继续。
                </p>
                <p>可在此停用或卸载，也能从 Windows 已安装的应用中卸载。操作前请先结束跟踪。</p>
              </div>
              {active && <Note>请先保存并结束本次跟踪，再管理服务。</Note>}
              <div className="grid gap-2 text-xs muted leading-relaxed min-w-0">
                <p className="break">安装位置 · {data.status.path || '无法读取'}</p>
                <p>
                  适配版本 {data.version} · 下载与程序文件各 {data.bytes ? bytes(data.bytes) : '未绑定'}
                  ，另需少量登记和历史记录空间
                </p>
                <p className="break">组件缓存 · {data.cache}</p>
                <p>本地构建未签名，仅核对主程序内置的 SHA-256。请确认主程序来源可信。</p>
                {data.hash && (
                  <div className="row gap-2">
                    <span className="break select-text">{data.hash}</span>
                    <IconButton label="复制组件摘要" onClick={() => copyText(data.hash)}>
                      <Copy size={14} />
                    </IconButton>
                  </div>
                )}
              </div>
              {!data.enabled ? (
                <Note>当前构建没有绑定组件，不能安装。请使用带校验信息的发布版。</Note>
              ) : data.available ? null : data.verified ? (
                <Note tone="good">组件大小和摘要已核对。安装前会再次核对。</Note>
              ) : (
                !active &&
                (installed || status === 'missing') && (
                  <>
                    <div className="row gap-2 flex-wrap">
                      <Button variant="outline" onClick={() => getFile()}>
                        <FolderOpen />
                        选择离线组件
                      </Button>
                      <Button variant="ghost" onClick={() => network(!online)}>
                        <CloudDownload />
                        从直链下载
                      </Button>
                    </div>
                    {online ? (
                      <div className="grid gap-2">
                        <Input
                          aria-label="组件 HTTPS 直链"
                          placeholder="https://…"
                          value={url}
                          onChange={(e) => input(e.target.value)}
                          autoComplete="off"
                        />
                        <p className="muted text-xs">
                          尚无内置公开下载源。仅当你有相同构建的 HTTPS 文件直链时使用，拒绝跳转。
                        </p>
                        <Button disabled={!url.trim().startsWith('https://')} onClick={() => getFile(true)}>
                          下载并校验
                        </Button>
                      </div>
                    ) : (
                      <p className="muted text-xs">
                        选择与本版一起提供的 AppZeroTrace.exe，只会先缓存并校验。
                      </p>
                    )}
                  </>
                )
              )}
            </div>
          ) : (
            <p>正在核对组件状态…</p>
          )}
        </Modal>
      )}
    </>
  )
}
export function Proof({ t, live = false }: { t: Trace; live?: boolean }) {
  const [view, show] = useState(false),
    [q, filter] = useState('')
  const list = (t.proof ?? []).filter((e) =>
    [e.image, e.kind, e.path, String(e.pid)].some((s) => s.toLowerCase().includes(q.toLowerCase())),
  )
  async function pause() {
    const data = await safe<Trace>({ op: 'pauseProof', flag: !t.proofPaused })
    if (data && useAZ.getState().activeTrace?.id === data.id) set({ activeTrace: data })
  }
  if (!t.proofActive && !t.proofTotal) return null
  return (
    <div className="row gap-2 flex-wrap my-2">
      <Button variant="outline" size="sm" onClick={() => show(true)}>
        <ShieldCheck />
        进程证据 · {t.proofTotal ?? 0}
      </Button>
      {live && t.proofActive && (
        <Button size="sm" variant="ghost" onClick={pause}>
          {t.proofPaused ? (
            <>
              <Play />
              继续增强
            </>
          ) : (
            <>
              <Pause />
              暂停增强
            </>
          )}
        </Button>
      )}
      {t.proofPaused && <Pill tone="warn">普通跟踪仍在运行</Pill>}
      {view && (
        <Modal
          wide
          className="trace-modal"
          title="安装进程证据"
          subtitle="路径写入或操作请求只供核对，不直接授权清理"
          close={() => show(false)}
          footer={<Button onClick={() => show(false)}>返回</Button>}
        >
          <Note>
            仅列出可归到安装进程树的事件，部分操作可能由其他服务代办。{live ? '实时显示最近 180 条。' : ''}
          </Note>
          <div className="my-3">
            <SearchField placeholder="按路径、进程或 PID 查找" value={q} onChange={filter} />
          </div>
          {list.length ? (
            <VirtualList
              items={list}
              height={72}
              reset={q}
              itemKey={(x) => [x.time, x.pid, x.kind, x.path].join('|')}
              render={(e) => (
                <button className="tool-row w-full text-left" onClick={() => copyText(e.path)} title={e.path}>
                  <div className="min-w-0 grow">
                    <strong className="block ellipsis">
                      {e.image} · PID {e.pid} · {e.kind}
                    </strong>
                    <p className="ellipsis">{e.path}</p>
                  </div>
                  <small>{dateTime(e.time, true)}</small>
                </button>
              )}
            />
          ) : (
            <Empty title="暂无可确认的进程事件" hint="普通跟踪结果会单独保存。" />
          )}
        </Modal>
      )}
    </div>
  )
}
