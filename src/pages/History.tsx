import { useState } from 'react'
import {
  Activity,
  Archive,
  ArrowRight,
  Box,
  ChevronRight,
  Clock,
  Copy,
  FileClock,
  Gamepad2,
  History,
  PackageMinus,
  PackagePlus,
  Power,
  RefreshCw,
  ShieldCheck,
  Trash2,
  TriangleAlert,
  Undo2,
  type LucideIcon,
} from 'lucide-react'
import {
  Button,
  Empty,
  Export,
  IconButton,
  Loading,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
} from '@/components/common'
import { SectionHeader } from '@/components/SectionHeader'
import { copyText, go, openTrace, plan, reveal, set, useAZ } from '@/lib/state'
import { cn, dateTime, matches } from '@/lib/utils'
import { libraryFocus } from './Library'
import { useResource } from '@/lib/useResource'
import type { JournalEntry as Event } from '@/lib/types'

const types: Record<string, [string, LucideIcon]> = {
  baseline: ['初始清单', Box],
  install: ['安装', PackagePlus],
  update: ['更新', RefreshCw],
  removed: ['登记消失', PackageMinus],
  uninstall: ['卸载', PackageMinus],
  vault: ['备份与隔离', Archive],
  startup: ['启动项', Power],
  restore: ['还原', Undo2],
  purge: ['永久清除', Trash2],
  recycle: ['回收站', Trash2],
  videos: ['视频管理', Archive],
  monitor: ['安装跟踪', Activity],
  mods: ['游戏与 MOD', Gamepad2],
  failure: ['跳过', TriangleAlert],
  point: ['系统还原', ShieldCheck],
}
const changes = ['install', 'update', 'removed', 'uninstall', 'baseline']
const backups = ['vault', 'restore', 'purge', 'point']
export default function HistoryPage() {
  const [q, search] = useState(''),
    [tab, change] = useState<'all' | 'app' | 'vault' | 'monitor' | 'warn'>('all'),
    [entry, choose] = useState<Event>()
  const { rows, loading, failed, reload } = useResource<Event>('history')
  const list = rows.filter(
    (e) =>
      (tab === 'all' ||
        (tab === 'app'
          ? changes.includes(e.kind)
          : tab === 'vault'
            ? backups.includes(e.kind)
            : tab === 'warn'
              ? e.level === 'warn'
              : e.kind === tab)) &&
      matches(q, e.title, e.detail, dateTime(e.time), types[e.kind]?.[0] || e.kind),
  )
  const app = useAZ((s) => s.apps.find((a) => a.id === entry?.target))
  const goTo = async (e: Event) => {
    choose(undefined)
    if (e.kind === 'monitor') {
      go('monitor')
      openTrace(e.target)
    } else if (backups.includes(e.kind)) go('vault')
    else if (e.kind === 'videos') go('videos', 'history')
    else if (e.kind === 'recycle') libraryFocus('recycle')
    else if (e.kind === 'startup') go('startup')
    else if (e.kind === 'mods') reveal(e.target, true)
    else if (app) set({ detail: app })
    else if (e.kind === 'removed') plan([e.target], 'remains')
    else go('library')
  }
  return (
    <>
      <SectionHeader
        page="history"
        subtitle="回看软件变化与净空的操作记录"
        actions={
          <>
            <IconButton label="刷新记录" onClick={reload}>
              <RefreshCw size={16} className={loading ? 'spin' : ''} />
            </IconButton>
            <Export type="history" />
          </>
        }
      />
      <div className="tool-tabs bar">
        <Tabs
          value={tab}
          change={change}
          options={[
            ['all', '全部', rows.length],
            ['app', '软件变化'],
            ['monitor', '安装跟踪'],
            ['vault', '备份与恢复'],
            ['warn', '需留意'],
          ]}
        />
        <SearchField value={q} onChange={search} hotkey placeholder="搜索事件或日期" />
      </div>
      {loading ? (
        <Loading />
      ) : !list.length ? (
        <Empty
          icon={FileClock}
          title={failed ? '读取时间线失败' : '这里还没有记录'}
          hint="刷新软件清单时会记录与上次相比的变化。"
        >
          {failed && <Button onClick={reload}>重试</Button>}
        </Empty>
      ) : (
        <VirtualList
          items={list}
          reset={q + tab}
          itemKey={(e) => e.id}
          height={78}
          render={(e, i) => {
            const [text, Icon] = types[e.kind] || ['系统', History]
            const day = dateTime(e.time).slice(0, 10),
              newDay = !i || day !== dateTime(list[i - 1].time).slice(0, 10)
            return (
              <button
                className={cn('tool-row timeline-row w-full text-left', newDay && 'new-day')}
                onClick={() => choose(e)}
              >
                <div className="date-stamp num">
                  {newDay && <b>{day}</b>}
                  <small>{dateTime(e.time, true).slice(11)}</small>
                </div>
                <div
                  className={cn(
                    'timeline-icon',
                    e.level === 'warn' ? 'warning' : e.level === 'ok' ? 'success' : '',
                  )}
                >
                  <Icon size={16} />
                </div>
                <div className="grow min-w-0">
                  <div className="row gap-2">
                    <strong className="ellipsis">{e.title}</strong>
                    <Pill tone={e.level === 'warn' ? 'warn' : ''}>{text}</Pill>
                  </div>
                  <p className="ellipsis">{e.detail}</p>
                </div>
                <ChevronRight size={16} />
              </button>
            )
          }}
        />
      )}
      <div className="footline">
        <Clock size={14} />
        清单比较记录发现变化的时间。此页展示最近 5,000 条，导出最多 10,000 条。
      </div>
      {entry && (
        <Modal
          title={entry.title}
          subtitle={dateTime(entry.time, true)}
          close={() => choose(undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => copyText(entry.title + '\n' + entry.detail)}>
                <Copy />
                复制
              </Button>
              <Button onClick={() => goTo(entry)}>
                {entry.kind === 'removed' && !app
                  ? '复查残留'
                  : entry.kind === 'videos'
                    ? '视频整理记录'
                    : entry.kind === 'recycle'
                      ? '查看回收站'
                      : entry.kind === 'monitor'
                        ? '打开跟踪记录'
                        : entry.kind === 'mods'
                          ? '定位配置'
                          : '查看关联内容'}
                <ArrowRight />
              </Button>
            </>
          }
        >
          <p className="break text-sm leading-6">{entry.detail}</p>
          {entry.kind === 'removed' && (
            <Note className="mt-4">登记消失也可能来自升级、重装或权限变化。复查时会先确认当前状态。</Note>
          )}
        </Modal>
      )}
    </>
  )
}
