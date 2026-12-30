import { useMemo, useState } from 'react'
import { motion } from 'motion/react'
import {
  Activity,
  Archive,
  ArrowRight,
  Box,
  ChevronLeft,
  ChevronRight,
  Clock,
  Copy,
  FileClock,
  FolderSync,
  Gamepad2,
  History,
  PackageMinus,
  PackagePlus,
  Power,
  RefreshCw,
  Settings,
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
import { useMotionEnabled } from '@/lib/appearance'
import { beginMove, copyText, go, openTrace, plan, reveal, set, useAZ } from '@/lib/state'
import { cn, dateTime, matches, searchTerms } from '@/lib/utils'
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
  deferred: ['复查', FileClock],
  relocate: ['同机换盘', FolderSync],
  settings: ['偏好设置', Settings],
  process: ['进程', Activity],
}
const changes = ['install', 'update', 'removed', 'uninstall', 'baseline']
const backups = ['vault', 'restore', 'purge', 'point', 'deferred']
const destination: Record<string, string> = {
  videos: '视频整理记录',
  recycle: '查看回收站',
  monitor: '打开跟踪记录',
  mods: '定位配置',
  startup: '启动与后台',
  relocate: '查看换盘记录',
  settings: '打开偏好设置',
}
export default function HistoryPage() {
  const animated = useMotionEnabled()
  const [q, search] = useState(''),
    [tab, change] = useState<'all' | 'app' | 'vault' | 'monitor' | 'warn'>('all'),
    [entry, choose] = useState<Event>()
  const { rows, loading, failed, reload } = useResource<Event>('history')
  const list = useMemo(() => {
    const terms = searchTerms(q)
    if (!terms.length && tab === 'all') return rows
    return rows.filter(
      (e) =>
        (tab === 'all' ||
          (tab === 'app'
            ? changes.includes(e.kind)
            : tab === 'vault'
              ? backups.includes(e.kind)
              : tab === 'warn'
                ? e.level === 'warn'
                : e.kind === tab)) &&
        (!terms.length ||
          matches(terms, e.title, e.detail, dateTime(e.time, true), types[e.kind]?.[0] || e.kind)),
    )
  }, [rows, q, tab])
  const current = entry ? list.findIndex((e) => e.id === entry.id) : -1
  const [entryType, EntryIcon] = types[entry?.kind || ''] || ['系统', History]
  const app = useAZ((s) => (entry ? s.apps.find((a) => a.id === entry.target) : undefined))
  const goTo = async (e: Event) => {
    choose(undefined)
    if (e.kind === 'monitor') {
      go('monitor')
      openTrace(e.target)
    } else if (backups.includes(e.kind)) go('vault')
    else if (e.kind === 'videos') go('videos', 'history')
    else if (e.kind === 'recycle') libraryFocus('recycle')
    else if (e.kind === 'startup') go('startup')
    else if (e.kind === 'relocate') beginMove([], true)
    else if (e.kind === 'settings') go('settings')
    else if (e.kind === 'mods') reveal(e.target, true)
    else if (app) set({ detail: app })
    else if (e.kind === 'removed') plan([e.target], 'remains')
    else go('library')
  }
  return (
    <>
      <SectionHeader
        page="history"
        subtitle="回看软件变化与轻卸的操作记录"
        actions={
          <>
            <IconButton label="刷新记录" onClick={reload} disabled={loading}>
              <RefreshCw size={16} className={loading ? 'spin' : ''} />
            </IconButton>
            <Export type="history" />
          </>
        }
      />
      <div className="tool-tabs bar recovery-filters">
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
          title={failed ? '读取时间线失败' : q || tab !== 'all' ? '没有匹配的记录' : '这里还没有记录'}
          hint={
            failed
              ? undefined
              : q || tab !== 'all'
                ? '可搜索事件名称、详情或日期。'
                : '刷新软件清单时会记录与上次相比的变化。'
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
      ) : (
        <VirtualList
          className="recovery-timeline"
          items={list}
          reset={q + tab}
          itemKey={(e) => e.id}
          height={78}
          render={(e, i) => {
            const [text, Icon] = types[e.kind] || ['系统', History]
            const stamp = dateTime(e.time, true)
            const day = stamp.slice(0, 10),
              newDay = !i || day !== dateTime(list[i - 1].time).slice(0, 10),
              last = i === list.length - 1 || day !== dateTime(list[i + 1].time).slice(0, 10)
            return (
              <button
                className={cn(
                  'tool-row timeline-row w-full text-left',
                  newDay && 'new-day',
                  last && 'last-of-day',
                )}
                aria-haspopup="dialog"
                onClick={() => choose(e)}
              >
                <span className="date-stamp num" title={stamp}>
                  <b>{day}</b>
                  <small>{stamp.slice(11)}</small>
                </span>
                <span className="recovery-track">
                  <span
                    className={cn(
                      'timeline-icon',
                      e.level === 'warn' ? 'warning' : e.level === 'ok' ? 'success' : '',
                    )}
                  >
                    <Icon size={16} />
                  </span>
                </span>
                <div className="grow min-w-0">
                  <div className="row gap-2">
                    <strong className="ellipsis" title={e.title}>
                      {e.title}
                    </strong>
                    <Pill tone={e.level === 'warn' ? 'warn' : ''}>{text}</Pill>
                  </div>
                  <p className="ellipsis" title={e.detail}>
                    {e.detail}
                  </p>
                </div>
                <ChevronRight size={16} />
              </button>
            )
          }}
        />
      )}
      <div className="footline recovery-history-foot">
        <Clock size={14} />
        <span>清单比较记录发现变化的时间。此页展示最近 5,000 条，导出最多 10,000 条。</span>
        {(q || tab !== 'all') && (
          <strong className="num" role="status">
            匹配 {list.length} 条
          </strong>
        )}
      </div>
      {entry && (
        <Modal
          className="recovery-event"
          title="操作详情"
          subtitle={dateTime(entry.time, true)}
          close={() => choose(undefined)}
          footer={
            <>
              {list.length > 1 && current !== -1 && (
                <div className="recovery-paging num">
                  <IconButton
                    label="上一条记录"
                    disabled={current === 0}
                    onClick={() => choose(list[current - 1])}
                  >
                    <ChevronLeft size={17} />
                  </IconButton>
                  <span aria-live="polite">
                    {current + 1} / {list.length}
                  </span>
                  <IconButton
                    label="下一条记录"
                    disabled={current === list.length - 1}
                    onClick={() => choose(list[current + 1])}
                  >
                    <ChevronRight size={17} />
                  </IconButton>
                </div>
              )}
              <div className="spacer" />
              <Button variant="ghost" onClick={() => copyText(entry.title + '\n' + entry.detail)}>
                <Copy />
                复制
              </Button>
              <Button onClick={() => goTo(entry)}>
                {backups.includes(entry.kind)
                  ? '打开恢复中心'
                  : destination[entry.kind] ||
                    (entry.kind === 'removed' && !app ? '复查残留' : '查看关联内容')}
                <ArrowRight />
              </Button>
            </>
          }
        >
          <motion.div
            key={entry.id}
            role="region"
            aria-label="记录正文"
            tabIndex={0}
            initial={animated ? { opacity: 0.45, y: 5 } : false}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: animated ? 0.17 : 0 }}
          >
            <div className="recovery-identity">
              <span
                className={cn(
                  'timeline-icon',
                  entry.level === 'warn' ? 'warning' : entry.level === 'ok' && 'success',
                )}
              >
                <EntryIcon size={17} />
              </span>
              <strong className="grow break" aria-live="polite">
                {entry.title}
              </strong>
              <Pill tone={entry.level === 'warn' ? 'warn' : ''}>{entryType}</Pill>
            </div>
            <p className="break text-sm leading-6">{entry.detail || '此条记录没有更多详情。'}</p>
            {entry.kind === 'removed' && (
              <Note className="mt-4">登记消失也可能来自升级、重装或权限变化。复查时会先确认当前状态。</Note>
            )}
          </motion.div>
        </Modal>
      )}
    </>
  )
}
