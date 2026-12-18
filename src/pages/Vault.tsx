import { useState, useEffect } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  Archive,
  ArchiveRestore,
  ArrowUpRight,
  CheckCircle,
  CheckCheck,
  ChevronDown,
  Copy,
  Database,
  FolderOpen,
  Info,
  Lock,
  MoreHorizontal,
  Power,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  ShieldPlus,
  Trash2,
  Undo2,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  IconButton,
  Loading,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
  spring,
} from '@/components/common'
import { SectionHeader } from '@/components/SectionHeader'
import { pick } from '@/lib/api'
import { beginMove, go, ask, bump, fail, refresh, run, safe, set, showOutcome, toast } from '@/lib/state'
import { useResource } from '@/lib/useResource'
import { bytes, cn, dateTime, itemLabels, matches, sum } from '@/lib/utils'
import type { Backup, Deferred, Outcome, Plan } from '@/lib/types'

type Action = 'restore' | 'purge' | 'verify' | 'swapSetting'
const labels: Record<string, string> = { copy: '备份', isolate: '隔离', disable: '停用' }
const modes = { swapSetting: '保留新设置并恢复旧版', restore: '还原', purge: '永久清除', verify: '校验' }
const isReg = (r: Backup) => /^HK(CU|LM)\\/i.test(r.source)
const canClone = (r: Backup) => !isReg(r) && r.kind !== 'startup'
export async function restorePoint() {
  if (
    !(await ask(
      '请求 Windows 创建还原点？',
      '需要管理员授权。此操作依赖 Windows 系统保护设置，系统可能复用近期的还原点。请另行备份重要文件。',
      '请求创建',
    ))
  )
    return
  const status = await run<string>('等待 Windows 系统保护', { op: 'restorePoint' }, false)
  if (status) {
    bump()
    toast(status)
  }
}
export default function Vault() {
  const { rows, loading, failed, reload } = useResource<Backup>('vault')
  const pending = useResource<Deferred>('pending')
  const [pendingView, togglePending] = useState(false)
  const review = async (d: Deferred) => {
    const data = await run<Plan>('重新核对占用与文件身份', { op: 'review', id: d.id })
    if (data) {
      togglePending(false)
      set({ plan: data })
    }
  }
  const forget = async (d: Deferred) => {
    if (
      await ask(
        '移除这条复查记录？',
        '文件和备份不受影响。全部复查记录移除后，也会取消净空添加的一次性登录提醒。',
        '移除记录',
      )
    ) {
      const r = await safe<null>({ op: 'forget', id: d.id })
      if (r !== undefined) {
        bump()
        if (pending.rows.length <= 1) togglePending(false)
      }
    }
  }
  const [q, search] = useState(''),
    [tab, change] = useState<'all' | 'isolate' | 'copy' | 'disable'>('all')
  const [chosen, select] = useState<string[]>([]),
    [detail, show] = useState<Backup>()
  const all = rows.filter(
    (r) => (tab === 'all' || r.action === tab) && matches(q, r.source, r.app, itemLabels[r.kind] || r.kind),
  )
  const selected = all.filter((r) => chosen.includes(r.id))
  const count = (action: string) => rows.filter((r) => r.action === action).length
  const total = sum(rows, (r) => r.bytes)
  const toggle = (id: string) => select((s) => (s.includes(id) ? s.filter((i) => i !== id) : [...s, id]))
  useEffect(() => {
    select([])
  }, [q, tab, loading])
  const apply = async (list: Backup[], mode: Action, alternate = false) => {
    if (!list.length) return
    const purge = mode === 'purge',
      verify = mode === 'verify'
    const name = alternate ? '还原为副本' : modes[mode]
    if (
      !verify &&
      !(await ask(
        name + ' ' + list.length + ' 项？',
        <>
          <p>
            {purge
              ? '这些备份与隔离内容将永久删除，之后无法通过净空恢复。请先确认软件、存档和启动项不再需要这些内容。'
              : mode === 'swapSetting'
                ? '请先关闭软件。净空将核对并另存重新生成的配置，恢复选中的旧设置。新配置仍可从恢复中心找回。'
                : alternate
                  ? '将在原位置旁创建新副本，不覆盖现有文件。'
                  : '先校验内容再还原到原始位置。已存在的文件或登记不会被覆盖，冲突项将保留在恢复中心。'}
          </p>
          <div className="confirm-list">
            {list.map((r) => (
              <div key={r.id}>
                {r.app} · {r.source}
              </div>
            ))}
          </div>
          <p>
            共 {bytes(sum(list, (r) => r.bytes))} 文件内容
            {list.some((r) => isReg(r)) ? '，包含注册表项目' : ''}。
          </p>
        </>,
        name,
        purge,
      ))
    )
      return
    show(undefined)
    const result = await run<Outcome[]>(name + '所选内容', {
      op: 'vaultAction',
      mode,
      ids: list.map((r) => r.id),
      flag: alternate,
    })
    if (!result) return
    select([])
    const text =
      result.length < list.length
        ? '已停止，后续项目没有处理。'
        : purge
          ? '已清除 ' +
            bytes(
              sum(
                result.filter((r) => r.ok),
                (r) => r.bytes,
              ),
            ) +
            ' 文件内容。'
          : verify
            ? '校验通过表示当前备份内容与记录一致。'
            : '备份副本会保留，成功还原的隔离记录将移出列表。'
    showOutcome(name + '结果', result, text)
    if (mode === 'restore') refresh()
  }
  const rebuild = async (other = false) => {
    let path = ''
    if (other) {
      try {
        path = (await pick('folder')) || ''
      } catch (e) {
        fail(e)
        return
      }
      if (!path) return
    }
    if (
      !(await ask(
        '检查并修复恢复索引？',
        <>
          <p>
            将在{path ? '指定隔离区' : '当前用户的默认恢复目录'}
            查找丢失的记录。只有原位置、加密清单和备份内容校验一致时才会重新加入。不会还原或删除文件。
          </p>
          {path && <p className="confirm-list">{path}</p>}
        </>,
        '检查索引',
      ))
    )
      return
    const result = await run<[number, number, number]>('修复恢复索引', { op: 'rebuild', path })
    bump()
    if (result)
      toast('重建 ' + result[0] + ' 条 · 已有 ' + result[1] + ' 条 · 跳过 ' + result[2] + ' 条', !!result[2])
  }
  const menu = (): import('@/components/common').MenuItem[] => [
    { label: '撤回视频整理', icon: ArchiveRestore, run: () => go('videos', 'history') },
    { label: '换盘记录与搬回', icon: ArchiveRestore, run: () => beginMove([], true) },
    { label: '重装保护与迁移包', icon: ArchiveRestore, run: () => go('transfer') },
    { label: '检查本机恢复索引', icon: RefreshCw, run: () => rebuild() },
    { label: '选择其他 .AppZero-Vault 目录', icon: FolderOpen, run: () => rebuild(true) },
    '-',
    { label: '创建系统还原点', icon: ShieldPlus, run: restorePoint },
    {
      label: '打开 Windows 系统还原',
      icon: ArrowUpRight,
      run: () => safe({ op: 'settings', mode: 'recovery' }),
    },
  ]
  return (
    <>
      <SectionHeader
        page="vault"
        subtitle="校验和还原净空备份的文件、注册表与启动项"
        actions={
          <>
            <IconButton label="重新读取备份" onClick={reload} disabled={loading}>
              <RefreshCw size={16} className={loading ? 'spin' : ''} />
            </IconButton>
            <Menu items={menu()}>
              <Button variant="outline">
                <ShieldPlus />
                恢复工具
                <ChevronDown />
              </Button>
            </Menu>
          </>
        }
      />
      <div className="vault-summary row">
        <div className="vault-mark">
          <ArchiveRestore size={25} />
        </div>
        <div className="grow min-w-0">
          <div className="row gap-2">
            <h2>{bytes(total)}</h2>
            <span className="muted text-xs">文件内容 · 共 {rows.length} 项</span>
          </div>
          <p className="muted text-xs mt-1">
            {rows.length
              ? '已隔离 ' +
                bytes(
                  sum(
                    rows.filter((r) => r.action === 'isolate'),
                    (r) => r.bytes,
                  ),
                ) +
                ' · 已备份 ' +
                bytes(
                  sum(
                    rows.filter((r) => r.action === 'copy'),
                    (r) => r.bytes,
                  ),
                )
              : '隔离仍占用磁盘空间。永久清除后无法还原。'}
          </p>
        </div>
        {!!pending.rows.length && (
          <Button variant="outline" onClick={() => togglePending(true)}>
            待复查 · {pending.rows.length}
          </Button>
        )}
        <Button variant="outline" onClick={() => apply(all, 'verify')} disabled={!all.length}>
          <CheckCheck />
          校验列表
        </Button>
      </div>
      <div className="bar tool-tabs">
        <Tabs
          value={tab}
          change={change}
          options={[
            ['all', '全部', rows.length],
            ['isolate', '已隔离', count('isolate')],
            ['copy', '备份', count('copy')],
            ['disable', '已停用', count('disable')],
          ]}
        />
        <SearchField hotkey placeholder="名称或原始路径" value={q} onChange={search} />
      </div>
      {loading ? (
        <Loading />
      ) : all.length ? (
        <>
          <div className="row col-strip">
            <Checkbox
              aria-label="全选当前列表"
              checked={selected.length === all.length || (selected.length ? 'indeterminate' : false)}
              onCheckedChange={(v) => select(v ? all.map((r) => r.id) : [])}
            />
            <span className="grow">软件 / 原始位置</span>
            <span className="vault-date">操作时间</span>
            <span className="vault-size">大小</span>
            <span className="vault-end" />
          </div>
          <VirtualList
            items={all}
            itemKey={(r) => r.id}
            reset={tab + q}
            height={70}
            render={(r) => {
              const Icon = isReg(r)
                ? Database
                : r.kind === 'startup'
                  ? Power
                  : r.kind === 'save'
                    ? ShieldCheck
                    : Archive
              return (
                <div className={cn('tool-row', chosen.includes(r.id) && 'is-picked')}>
                  <Checkbox
                    aria-label={'选择 ' + r.source}
                    checked={chosen.includes(r.id)}
                    onCheckedChange={() => toggle(r.id)}
                  />
                  <button className="row gap-3 grow min-w-0 text-left" onClick={() => show(r)}>
                    <span className="small-mark">
                      <Icon />
                    </span>
                    <div className="grow min-w-0">
                      <div className="row gap-1.5">
                        <strong className="ellipsis">{r.app}</strong>
                        <Pill tone={r.action === 'copy' ? 'good' : 'brand'}>{labels[r.action]}</Pill>
                        <small className="muted ellipsis">{itemLabels[r.kind] || r.kind}</small>
                        {r.status !== 'ready' && <Pill tone="warn">待校验</Pill>}
                      </div>
                      <p className="ellipsis" title={r.source}>
                        {r.source}
                      </p>
                    </div>
                  </button>
                  <small className="vault-date muted num">{dateTime(r.time)}</small>
                  <small className="vault-size num">{isReg(r) ? r.files + ' 项' : bytes(r.bytes)}</small>
                  <div className="vault-end row gap-1">
                    <IconButton label="还原" onClick={() => apply([r], 'restore')}>
                      <Undo2 size={16} />
                    </IconButton>
                    <Menu
                      items={[
                        { label: '查看详情', icon: Info, run: () => show(r) },
                        {
                          label: '选择同一批次',
                          icon: CheckCheck,
                          run: () => {
                            const batch = all.filter((v) => v.batch === r.batch)
                            select(batch.map((v) => v.id))
                            toast('已选当前列表中同一批次的 ' + batch.length + ' 项')
                          },
                        },
                        { label: '校验完整性', icon: CheckCircle, run: () => apply([r], 'verify') },
                        ...(r.kind === 'setting' && r.action === 'isolate'
                          ? [
                              {
                                label: '保留新设置并恢复旧版',
                                icon: Undo2,
                                run: () => apply([r], 'swapSetting'),
                              },
                            ]
                          : []),
                        {
                          label: '还原为副本',
                          icon: Copy,
                          run: () => apply([r], 'restore', true),
                          disabled: !canClone(r),
                        },
                        '-',
                        {
                          label: '永久清除',
                          icon: Trash2,
                          run: () => apply([r], 'purge'),
                          danger: true,
                          disabled: r.action === 'disable',
                        },
                      ]}
                    >
                      <button className="icon-btn" aria-label={'更多恢复操作 ' + r.app}>
                        <MoreHorizontal size={18} />
                      </button>
                    </Menu>
                  </div>
                </div>
              )
            }}
          />
        </>
      ) : (
        <Empty
          icon={ShieldCheck}
          title={
            failed ? '无法读取恢复清单' : q || tab !== 'all' ? '此分类没有匹配内容' : '还没有需要恢复的项目'
          }
          hint="卸载前主动备份，或将残留隔离后，可在这里校验与还原。"
        >
          {failed && <Button onClick={reload}>重试</Button>}
        </Empty>
      )}
      <AnimatePresence>
        {selected.length > 0 ? (
          <motion.div
            key="actions"
            className="action-line row gap-2"
            initial={{ y: 15, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            exit={{ y: 15, opacity: 0 }}
            transition={spring}
          >
            <strong className="text-sm">
              已选 {selected.length} 项 · {bytes(sum(selected, (r) => r.bytes))}
            </strong>
            <button className="inline-link" onClick={() => select([])}>
              取消
            </button>
            <div className="spacer" />
            <Button
              variant="ghost"
              size="sm"
              className="danger-text"
              disabled={selected.some((r) => r.action === 'disable')}
              onClick={() => apply(selected, 'purge')}
            >
              <Trash2 />
              永久清除
            </Button>
            <Button variant="outline" size="sm" onClick={() => apply(selected, 'verify')}>
              校验
            </Button>
            <Button size="sm" onClick={() => apply(selected, 'restore')}>
              <RotateCcw />
              还原所选
            </Button>
          </motion.div>
        ) : (
          <div key="foot" className="footline">
            <Lock size={14} />
            恢复记录绑定当前 Windows 用户，移动净空前请保留本机数据和隔离目录。
          </div>
        )}
        {pendingView && (
          <Modal key="pending" title="待复查" close={() => togglePending(false)}>
            <Note>
              仅当目标身份和内容均与上次一致时才能进入预演。文件已处理、变化或无需重试时，可以移除记录。
            </Note>
            {pending.rows.map((d) => (
              <div key={d.id} className="process-row">
                <div className="bar">
                  <strong className="ellipsis">{d.title}</strong>
                  <small className="muted">{dateTime(d.created)}</small>
                </div>
                {d.targets.map((t) => (
                  <p key={t.location} className="break muted">
                    {t.location}
                  </p>
                ))}
                <div className="row justify-end gap-2 mt-3">
                  <Button variant="ghost" size="sm" onClick={() => forget(d)}>
                    移除记录
                  </Button>
                  <Button size="sm" onClick={() => review(d)}>
                    重新预演
                  </Button>
                </div>
              </div>
            ))}
          </Modal>
        )}
        {detail && (
          <Modal
            key={detail.id}
            title="恢复记录"
            close={() => show(undefined)}
            footer={
              <>
                {canClone(detail) && (
                  <Button variant="outline" onClick={() => apply([detail], 'restore', true)}>
                    还原为副本
                  </Button>
                )}
                <Button onClick={() => apply([detail], 'restore')}>还原到原位</Button>
              </>
            }
          >
            <div className="kv-list">
              {[
                ['应用', detail.app],
                ['类型', labels[detail.action] + ' · ' + itemLabels[detail.kind]],
                ['时间', dateTime(detail.time, true)],
                ['原始位置', detail.source],
                ['保管位置', detail.storage],
                ['批次', detail.batch],
                ['内容', detail.files + ' 项 · ' + bytes(detail.bytes)],
              ].map(([s, v]) => (
                <div key={s}>
                  <small>{s}</small>
                  <div className="break">{v}</div>
                </div>
              ))}
            </div>
            <Note>净空只恢复此记录覆盖的内容，不能自动重建原厂安装程序完成的全部改动。</Note>
          </Modal>
        )}
      </AnimatePresence>
    </>
  )
}
