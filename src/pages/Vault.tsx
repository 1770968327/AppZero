import { useState, useEffect, useMemo } from 'react'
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
import { useMotionEnabled } from '@/lib/appearance'
import {
  beginMove,
  go,
  ask,
  bump,
  copyText,
  fail,
  refresh,
  run,
  restorePoint,
  safe,
  set,
  showOutcome,
  toast,
} from '@/lib/state'
import { useResource } from '@/lib/useResource'
import { bytes, cn, dateTime, itemLabels, matches, searchTerms, sum } from '@/lib/utils'
import type { Backup, Deferred, Outcome, Plan } from '@/lib/types'

type Action = 'restore' | 'purge' | 'verify' | 'swapSetting'
const labels: Record<string, string> = { copy: '备份', isolate: '隔离', disable: '停用' }
const modes = { swapSetting: '保留新设置并恢复旧版', restore: '还原', purge: '永久清除', verify: '校验' }
const isReg = (r: Backup) => /^HK(CU|LM)\\/i.test(r.source)
const canClone = (r: Backup) => !isReg(r) && r.kind !== 'startup'
function BackupMark({ item }: { item: Backup }) {
  const Icon = isReg(item)
    ? Database
    : item.kind === 'startup'
      ? Power
      : item.kind === 'save'
        ? ShieldCheck
        : Archive
  return (
    <span className="small-mark" data-action={item.action} aria-hidden="true">
      <Icon />
    </span>
  )
}

export default function Vault() {
  const animated = useMotionEnabled()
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
        '文件和备份不受影响。全部复查记录移除后，也会取消轻卸添加的一次性登录提醒。',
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
  const all = useMemo(() => {
    const terms = searchTerms(q)
    if (tab === 'all' && !terms.length) return rows
    return rows.filter(
      (r) =>
        (tab === 'all' || r.action === tab) &&
        (!terms.length || matches(terms, r.source, r.app, itemLabels[r.kind] || r.kind)),
    )
  }, [rows, q, tab])
  const selectedIds = useMemo(() => new Set(chosen), [chosen])
  const selected = useMemo(
    () => (selectedIds.size ? all.filter((r) => selectedIds.has(r.id)) : []),
    [all, selectedIds],
  )
  const hasDisabled = selected.some((r) => r.action === 'disable')
  const { total, isolated, copies, disabled } = useMemo(() => {
    const forAction = (action: string) => {
      const items = rows.filter((r) => r.action === action)
      return { count: items.length, size: sum(items, (r) => r.bytes) }
    }
    return {
      total: sum(rows, (r) => r.bytes),
      isolated: forAction('isolate'),
      copies: forAction('copy'),
      disabled: forAction('disable'),
    }
  }, [rows])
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
              ? '这些备份与隔离内容将永久删除，之后无法通过轻卸恢复。请先确认软件、存档和启动项不再需要这些内容。'
              : mode === 'swapSetting'
                ? '请先关闭软件。轻卸将核对并另存重新生成的配置，恢复选中的旧设置。新配置仍可从恢复中心找回。'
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
        subtitle="校验和还原轻卸备份的文件、注册表与启动项"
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
      <div className="vault-summary row recovery-summary">
        <div className="recovery-stack" aria-hidden="true">
          <span className="vault-mark">
            <ArchiveRestore size={25} />
          </span>
        </div>
        <div className="recovery-total num">
          <div className="row gap-2">
            <h2>{loading || failed ? '—' : bytes(total)}</h2>
            <span className="muted text-xs">
              {loading ? '正在读取备份' : failed ? '无法读取备份' : '文件内容 · 共 ' + rows.length + ' 项'}
            </span>
          </div>
          {total ? (
            <>
              <div className="recovery-meter" aria-hidden="true">
                <i style={{ flexGrow: isolated.size }} />
                <i style={{ flexGrow: copies.size }} />
                <i style={{ flexGrow: disabled.size }} />
              </div>
              <div className="recovery-legend">
                <span>隔离 {bytes(isolated.size)}</span>
                <span>备份 {bytes(copies.size)}</span>
                {!!disabled.size && <span>停用 {bytes(disabled.size)}</span>}
              </div>
            </>
          ) : (
            <p className="muted text-xs mt-1">
              {rows.some(isReg)
                ? '注册表项目按项数显示，不计文件大小。'
                : '隔离仍占用磁盘空间。永久清除后无法还原。'}
            </p>
          )}
        </div>
        {!!pending.rows.length && (
          <Button
            className="recovery-review"
            variant="outline"
            aria-haspopup="dialog"
            onClick={() => togglePending(true)}
          >
            待复查 · {pending.rows.length}
          </Button>
        )}
        <Button
          variant="outline"
          title={'校验当前列表中的 ' + all.length + ' 项'}
          onClick={() => apply(all, 'verify')}
          disabled={!all.length}
        >
          <CheckCheck />
          校验列表
        </Button>
      </div>
      <div className="bar tool-tabs recovery-filters">
        <Tabs
          value={tab}
          change={change}
          options={[
            ['all', '全部', rows.length],
            ['isolate', '已隔离', isolated.count],
            ['copy', '备份', copies.count],
            ['disable', '已停用', disabled.count],
          ]}
        />
        <SearchField hotkey placeholder="名称或原始路径" value={q} onChange={search} />
      </div>
      {loading ? (
        <Loading />
      ) : all.length ? (
        <>
          <div className="row col-strip recovery-columns">
            <Checkbox
              aria-label="全选当前列表"
              checked={selected.length === all.length || (selected.length ? 'indeterminate' : false)}
              onCheckedChange={(v) => select(v ? all.map((r) => r.id) : [])}
            />
            <span className="grow">软件 / 原始位置{q.trim() && ' · ' + all.length + ' 项'}</span>
            <span className="vault-date">操作时间</span>
            <span className="vault-size">大小</span>
            <span className="vault-end" />
          </div>
          <VirtualList
            className="recovery-list"
            items={all}
            itemKey={(r) => r.id}
            reset={tab + q}
            height={70}
            render={(r) => (
              <div className={cn('tool-row', selectedIds.has(r.id) && 'is-picked')}>
                <Checkbox
                  aria-label={'选择 ' + r.source}
                  checked={selectedIds.has(r.id)}
                  onCheckedChange={() => toggle(r.id)}
                />
                <button
                  className="row gap-3 grow min-w-0 text-left"
                  aria-haspopup="dialog"
                  onClick={() => show(r)}
                >
                  <BackupMark item={r} />
                  <div className="grow min-w-0">
                    <div className="row gap-1.5">
                      <strong className="ellipsis" title={r.app}>
                        {r.app}
                      </strong>
                      <Pill tone={r.action === 'copy' ? 'good' : r.action === 'disable' ? '' : 'brand'}>
                        {labels[r.action] || r.action}
                      </Pill>
                      <small className="muted ellipsis">{itemLabels[r.kind] || r.kind}</small>
                      {r.status !== 'ready' && <Pill tone="warn">待校验</Pill>}
                    </div>
                    <p className="ellipsis" title={r.source}>
                      {r.source}
                    </p>
                  </div>
                </button>
                <small className="vault-date muted num" title={dateTime(r.time, true)}>
                  {dateTime(r.time).slice(0, 10)}
                  <span>{dateTime(r.time).slice(11)}</span>
                </small>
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
            )}
          />
        </>
      ) : (
        <Empty
          icon={ShieldCheck}
          title={
            failed ? '无法读取恢复清单' : q || tab !== 'all' ? '此分类没有匹配内容' : '还没有需要恢复的项目'
          }
          hint={
            failed
              ? '请重新读取本机备份。'
              : q || tab !== 'all'
                ? '可尝试其他软件名称或原始路径。'
                : '卸载前主动备份，或将残留隔离后，可在这里校验与还原。'
          }
        >
          {failed ? (
            <Button onClick={reload}>重试</Button>
          ) : (
            (q || tab !== 'all') && (
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  search('')
                  change('all')
                }}
              >
                显示全部记录
              </Button>
            )
          )}
        </Empty>
      )}
      <div className="recovery-foot">
        {selected.length > 0 ? (
          <motion.div
            key="actions"
            className="action-line row gap-2"
            initial={animated ? { y: 9, opacity: 0, scale: 0.99 } : false}
            animate={{ y: 0, opacity: 1, scale: 1 }}
            transition={animated ? spring : { duration: 0 }}
          >
            <strong className="text-sm num" role="status">
              已选 <b key={selected.length}>{selected.length}</b> 项 · {bytes(sum(selected, (r) => r.bytes))}
            </strong>
            <button className="inline-link" onClick={() => select([])}>
              取消
            </button>
            <div className="spacer" />
            <Button
              variant="ghost"
              size="sm"
              className="danger-text"
              title={hasDisabled ? '包含停用项，不能永久清除' : undefined}
              disabled={hasDisabled}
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
            恢复记录绑定当前 Windows 用户，移动轻卸前请保留本机数据和隔离目录。
          </div>
        )}
      </div>
      <AnimatePresence>
        {pendingView && (
          <Modal key="pending" className="recovery-pending" title="待复查" close={() => togglePending(false)}>
            <Note>
              仅当目标身份和内容均与上次一致时才能进入预演。文件已处理、变化或无需重试时，可以移除记录。
            </Note>
            {pending.rows.map((d) => (
              <div key={d.id} className="process-row">
                <div className="bar">
                  <strong className="break">{d.title}</strong>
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
            className="recovery-record"
            close={() => show(undefined)}
            footer={
              <>
                <Button variant="ghost" onClick={() => apply([detail], 'verify')}>
                  <CheckCheck />
                  校验
                </Button>
                <div className="spacer" />
                {canClone(detail) && (
                  <Button variant="outline" onClick={() => apply([detail], 'restore', true)}>
                    还原为副本
                  </Button>
                )}
                <Button onClick={() => apply([detail], 'restore')}>还原到原位</Button>
              </>
            }
          >
            <div className="recovery-identity">
              <BackupMark item={detail} />
              <div className="grow min-w-0">
                <strong className="break">{detail.app}</strong>
                <p className="muted text-xs num">{dateTime(detail.time, true)}</p>
              </div>
              <Pill tone={detail.action === 'copy' ? 'good' : 'brand'}>
                {labels[detail.action] || detail.action}
              </Pill>
              {detail.status !== 'ready' && <Pill tone="warn">待校验</Pill>}
            </div>
            <div className="kv-list">
              {[
                ['类型', itemLabels[detail.kind] || detail.kind],
                ['内容', detail.files + ' 项' + (isReg(detail) ? '' : ' · ' + bytes(detail.bytes))],
                ['原始位置', detail.source],
                ['保管位置', detail.storage],
                ['批次', detail.batch],
              ].map(([s, v]) => (
                <div key={s}>
                  <small>{s}</small>
                  <div className="break">{v || '—'}</div>
                  {v && (s === '原始位置' || s === '保管位置') && (
                    <IconButton label={'复制' + s} onClick={() => copyText(v)}>
                      <Copy size={15} />
                    </IconButton>
                  )}
                </div>
              ))}
            </div>
            <Note>轻卸只恢复此记录覆盖的内容，不能自动重建原厂安装程序完成的全部改动。</Note>
          </Modal>
        )}
      </AnimatePresence>
    </>
  )
}
