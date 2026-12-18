import { useEffect, useState, useMemo } from 'react'
import {
  ArrowLeft,
  ArrowRight,
  Boxes,
  ChartPie,
  ChevronDown,
  FolderSync,
  Group,
  History,
  PackageMinus,
  ScanSearch,
  Trash2,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Glyph,
  Input,
  Loading,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
} from './common'
import { beginTransfer, get, plan, run, safe, set, toast, useAZ } from '@/lib/state'
import { kindText, locked, matches, cn } from '@/lib/utils'
import type { AppInfo, Mode } from '@/lib/types'
import { toggleSet } from '@/lib/transfer'

type GroupEntry = { id: string; name: string; manual: boolean; members: string[] }
type Proof = { evidence: Record<string, string[]>; shared: Record<string, string[]>; warnings: string[] }
const sortList = (groups: GroupEntry[]) =>
  groups.sort(
    (a, b) =>
      Number(b.manual) - Number(a.manual) ||
      b.members.length - a.members.length ||
      a.name.localeCompare(b.name, 'zh-Hans-CN'),
  )
export function Families({ seed }: { seed: string[] }) {
  const apps = useAZ((s) => s.apps)
  const [groups, replace] = useState<GroupEntry[]>(),
    [active, focus] = useState(''),
    [q, search] = useState(''),
    [pick, choose] = useState(new Set(seed.length > 1 ? seed : [])),
    [proof, show] = useState<Proof>()
  const [renaming, edit] = useState(seed.length > 1),
    [input, type] = useState(''),
    [tab, swap] = useState<'apps' | 'shared'>('apps')
  const byId = useMemo(() => new Map(apps.map((a) => [a.id, a])), [apps])
  const items = (g: GroupEntry) => g.members.map((id) => byId.get(id)).filter((a): a is AppInfo => !!a)
  const group = groups?.find((g) => g.id === active)
  const results =
    groups?.filter((g) =>
      matches(q, g.name, ...items(g).map((a) => a.name + ' ' + a.publisher + ' ' + a.version)),
    ) || []
  const members = group ? items(group) : []
  const shown = members.filter((a) => matches(q, a.name, a.version, a.publisher, a.location))
  const changes = apps.filter((a) => pick.has(a.id))
  const shared = Object.entries(proof?.shared || {}).filter(([path, users]) => matches(q, path, ...users))
  const subset = shown.filter((a) => pick.has(a.id)).length
  const close = () => set({ familySeed: undefined })
  useEffect(() => {
    let mounted = true
    void safe<GroupEntry[]>({ op: 'familyList' }).then((data) => {
      if (!mounted) return
      replace(sortList(data || []))
      if (seed.length === 1) focus(data?.find((g) => g.members.includes(seed[0]))?.id || '')
    })
    return () => {
      mounted = false
    }
  }, [seed])
  useEffect(() => {
    let mounted = true
    show(undefined)
    if (group)
      void safe<Proof>({ op: 'familyInspect', ids: group.members }).then((data) => {
        if (mounted) show(data)
      })
    return () => {
      mounted = false
    }
  }, [group])
  function enter(id = '') {
    focus(id)
    search('')
    swap('apps')
    choose(new Set())
    show(undefined)
  }
  async function change(clear = false) {
    if (!clear && !input.trim()) return
    const data = await run<GroupEntry[]>(
      '保存显示分组',
      { op: 'familyChange', ids: [...pick], name: clear ? '' : input.trim() },
      false,
    )
    if (data) {
      replace(sortList(data))
      enter(data.find((g) => g.members.includes(changes[0].id))?.id)
      type('')
      edit(false)
      toast(clear ? '已恢复原分组' : '已更新显示分组')
    }
  }
  async function preview(mode: Mode, ids = [...pick]) {
    await plan(ids, mode)
    if (get().plan) close()
  }
  return (
    <Modal
      className="az-families"
      wide
      title={group ? group.name : '软件家族'}
      subtitle={
        group
          ? (group.manual ? '手动分组' : '按发布者整理') + ' · ' + members.length + ' 个登记项'
          : '按发布者查找主程序、其他版本与组件'
      }
      close={close}
      footer={
        !group ? (
          <Button onClick={close}>完成</Button>
        ) : (
          <>
            <Button variant="ghost" onClick={() => enter()}>
              <ArrowLeft />
              分组
            </Button>
            <div className="spacer" />
            <Button
              variant="outline"
              disabled={members.length > 500}
              onClick={() => preview('analyse', group.members)}
            >
              <ChartPie />
              家族占用
            </Button>
            <Menu
              items={[
                {
                  label: '分析所选与影响',
                  icon: ScanSearch,
                  disabled: changes.length > 500,
                  run: () => preview('analyse'),
                },
                { label: '备份资料', icon: FolderSync, run: () => beginTransfer([...pick]) },
                {
                  label: '常规卸载预演',
                  icon: PackageMinus,
                  disabled:
                    changes.length > 500 ||
                    changes.some((a) => locked(a) || a.issue || a.kind === 'portable'),
                  run: () => preview('normal'),
                },
                {
                  label: '强制移除预演',
                  icon: Trash2,
                  danger: true,
                  disabled: changes.length > 500 || changes.some((a) => locked(a) || a.kind === 'store'),
                  run: () => preview('force'),
                },
                '-',
                {
                  label: '移到自定义分组',
                  icon: Group,
                  run: () => {
                    type('')
                    edit(true)
                  },
                },
                { label: '恢复原分组', icon: History, disabled: !group.manual, run: () => change(true) },
              ]}
            >
              <Button disabled={!pick.size}>
                处理所选 · {pick.size}
                <ChevronDown />
              </Button>
            </Menu>
          </>
        )
      }
    >
      {!groups ? (
        <Loading />
      ) : (
        <>
          <Note>
            同一厂商可能有多个独立产品。分组只改变显示，卸载和清理仍需逐项核对。共用位置在占用分析中去重。
          </Note>
          <div className="bar tool-tabs">
            {group ? (
              <Tabs
                value={tab}
                options={[
                  ['apps', '软件与组件', members.length],
                  ['shared', '共用位置', Object.keys(proof?.shared || {}).length],
                ]}
                change={(v) => {
                  swap(v)
                  search('')
                }}
              />
            ) : (
              <span className="muted text-xs">{results.length} 个分组</span>
            )}
            <SearchField
              value={q}
              onChange={search}
              placeholder={group ? '筛选名称或路径' : '查找厂商或软件'}
            />
          </div>
          {!group ? (
            results.length ? (
              <VirtualList
                items={results}
                itemKey={(g) => g.id}
                reset={q}
                height={67}
                render={(g) => (
                  <button className="tool-row text-left w-full" onClick={() => enter(g.id)}>
                    <span className="small-mark">
                      <Boxes />
                    </span>
                    <div className="grow min-w-0">
                      <strong className="ellipsis block">{g.name}</strong>
                      <p className="ellipsis">
                        {items(g)
                          .slice(0, 5)
                          .map((a) => a.name)
                          .join(' · ')}
                      </p>
                    </div>
                    {g.manual ? (
                      <Pill tone="brand">自定义</Pill>
                    ) : g.id.startsWith('one:') ? (
                      <Pill>无发布者</Pill>
                    ) : null}
                    <Pill>{g.members.length} 款</Pill>
                    <ArrowRight size={15} />
                  </button>
                )}
              />
            ) : (
              <Empty title="没有匹配的分组" />
            )
          ) : tab === 'shared' ? (
            !proof ? (
              <Loading />
            ) : (
              <>
                {proof.warnings.length > 0 && <Note tone="warn">{proof.warnings.join(' ')}</Note>}
                {shared.length ? (
                  <VirtualList
                    items={shared}
                    itemKey={(r) => r[0]}
                    height={76}
                    render={([path, names]) => (
                      <div className="tool-row">
                        <span className="small-mark">
                          <Boxes />
                        </span>
                        <div className="min-w-0 grow">
                          <strong className="ellipsis block" title={path}>
                            {path}
                          </strong>
                          <p className="ellipsis" title={names.join(' · ')}>
                            {names.join(' · ')}
                          </p>
                        </div>
                        <Pill tone="warn">需保留</Pill>
                      </div>
                    )}
                  />
                ) : (
                  <Empty
                    icon={Boxes}
                    title="未发现匹配的共用位置"
                    hint="安装目录、卸载命令和已知配置并不覆盖所有依赖。"
                  />
                )}
              </>
            )
          ) : (
            <>
              <div className="row gap-3 text-xs muted py-2 pl-2">
                <Checkbox
                  aria-label="选择当前分组"
                  checked={subset ? (subset === shown.length ? true : 'indeterminate') : false}
                  disabled={!shown.length}
                  onCheckedChange={() =>
                    choose(
                      toggleSet(
                        pick,
                        shown.map((a) => a.id),
                      ),
                    )
                  }
                />
                当前 {shown.length} 项 · 同名版本可分别选择
              </div>
              <VirtualList
                items={shown}
                reset={q + active}
                itemKey={(a) => a.id}
                height={82}
                render={(a) => (
                  <div className={cn('tool-row', pick.has(a.id) && 'is-picked')}>
                    <Checkbox
                      checked={pick.has(a.id)}
                      aria-label={'选择 ' + a.name}
                      onCheckedChange={() => choose(toggleSet(pick, [a.id]))}
                    />
                    <Glyph app={a} size={34} />
                    <button
                      className="text-left min-w-0 grow"
                      onClick={() => choose(toggleSet(pick, [a.id]))}
                    >
                      <span className="row gap-2">
                        <strong className="ellipsis">{a.name}</strong>
                        <Pill>{a.version || kindText[a.kind]}</Pill>
                        {locked(a) && <Pill tone="warn">受保护</Pill>}
                      </span>
                      <p className="ellipsis" title={a.location}>
                        {a.publisher || '发布者未知'} · {a.location || a.registry || a.family}
                      </p>
                      <p className="ellipsis" title={proof?.evidence[a.id]?.join(' · ')}>
                        {proof?.evidence[a.id]?.join(' · ') || '正在检查关联…'}
                      </p>
                    </button>
                  </div>
                )}
              />
            </>
          )}
        </>
      )}
      {renaming && (
        <Modal
          title="自定义显示分组"
          subtitle={'移动 ' + changes.length + ' 个登记项，输入已有组名即可合并显示'}
          close={() => edit(false)}
          footer={
            <Button disabled={!input.trim() || !changes.length} onClick={() => change()}>
              保存分组
            </Button>
          }
        >
          <Input
            value={input}
            onChange={(e) => type(e.target.value)}
            maxLength={64}
            placeholder="例如 日常设计工具"
          />
          <p className="muted text-sm mt-4">
            {changes
              .slice(0, 20)
              .map((a) => a.name)
              .join(' · ')}
            {changes.length > 20 ? ' …' : ''}
          </p>
        </Modal>
      )}
    </Modal>
  )
}
