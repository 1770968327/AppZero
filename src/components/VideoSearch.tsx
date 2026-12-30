import { Dialog } from 'radix-ui'
import { motion } from 'motion/react'
import {
  ArrowUpRight,
  Check,
  ChevronRight,
  FileSearch,
  Folder,
  Minus,
  PanelsTopLeft,
  Pause,
  Play,
  ScanLine,
  Square,
} from 'lucide-react'
import { Button, spring, useReturnFocus } from './common'
import { useMotionEnabled } from '@/lib/appearance'
import { bytes, cn } from '@/lib/utils'
import { scopes, type Data } from '@/pages/video/model'
import {
  useVideoSearch,
  controlSearch,
  minimizeSearch,
  showSearch,
  type SearchProgress,
} from '@/lib/videoSearch'

const number = (n: number) => n.toLocaleString('zh-CN')
const compact = (n: number) =>
  n >= 100000000 ? (n / 100000000).toFixed(1) + '亿' : n >= 10000 ? (n / 10000).toFixed(1) + '万' : String(n)
const title = (t: SearchProgress) =>
  ({
    running: '正在查找视频',
    paused: '查找已暂停',
    pausing: '正在暂停',
    stopping: '正在保存',
    complete: '查找完成',
    stopped: '已停止查找',
    failed: '查找未完成',
  })[t.state]

function Rail({ task }: { task: SearchProgress }) {
  return (
    <div className="vs-rail" aria-hidden="true" data-state={task.state}>
      <i />
    </div>
  )
}
function Controls({ task, side = false }: { task: SearchProgress; side?: boolean }) {
  const busy = useVideoSearch((s) => s.sending) || ['pausing', 'stopping'].includes(task.state)
  const paused = task.state === 'paused'
  const PauseIcon = paused ? Play : Pause
  const pauseText = paused ? '继续' : '暂停'
  return (
    <>
      <button
        className="vs-action"
        type="button"
        disabled={busy}
        title={pauseText + '查找'}
        aria-label={pauseText + '查找'}
        onClick={() => controlSearch(paused ? 'resume' : 'pause')}
      >
        <PauseIcon size={14} />
        <span>{pauseText}</span>
      </button>
      <button
        className="vs-action vs-stop"
        type="button"
        disabled={busy}
        title="停止并保留已找到的视频"
        aria-label="停止并保留"
        onClick={() => controlSearch('stop')}
      >
        <Square size={13} />
        <span>{side ? '停止' : '停止并保留'}</span>
      </button>
    </>
  )
}
export function SearchCard() {
  const task = useVideoSearch((s) => s.task)
  const active = useVideoSearch((s) => s.active)
  if (!task)
    return (
      <div className="vs-pending" role="status">
        <FileSearch size={16} /> 准备查找
      </div>
    )
  const Icon = task.state === 'paused' ? Pause : active ? ScanLine : Check
  const details = `已检查 ${number(task.examined)} 个文件 · 找到 ${number(task.found)} 个视频`
  return (
    <div className={cn('vs-card', !active && 'vs-done')} data-state={task.state}>
      <button
        type="button"
        className="vs-more"
        onClick={showSearch}
        disabled={!active}
        aria-label={active ? '查看查找进度' : title(task)}
        aria-description={details}
        title={title(task) + ' · ' + details}
      >
        <span className="vs-caption" aria-live="polite">
          <Icon size={16} />
          <b>{title(task)}</b>
          {active && <ArrowUpRight size={14} className="vs-arrow" />}
        </span>
        <span className="vs-counts" data-long={task.examined >= 10000000 || undefined}>
          <span>
            已检查 <b>{number(task.examined)}</b> <span>个文件</span>
          </span>
          <span>
            找到 <b>{number(task.found)}</b> <span>个视频</span>
          </span>
        </span>
        <span className="vs-short">
          <span>
            已查 <b>{compact(task.examined)}</b>
          </span>
          <span>
            视频 <b>{compact(task.found)}</b>
          </span>
        </span>
      </button>
      <Rail task={task} />
      {active && (
        <div className="vs-buttons">
          <Controls task={task} side />
        </div>
      )}
    </div>
  )
}

export function SearchDialog() {
  const task = useVideoSearch((s) => s.task)
  const open = useVideoSearch((s) => s.open && s.active)
  const animate = useMotionEnabled()
  const restore = useReturnFocus(open && !!task)
  if (!open || !task) return null
  return (
    <Dialog.Root
      open
      onOpenChange={(v) => {
        if (!v) minimizeSearch()
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay asChild>
          <motion.div
            className="scrim vs-scrim"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: animate ? 0.14 : 0 }}
          />
        </Dialog.Overlay>
        <div className="modal-holder">
          <Dialog.Content
            asChild
            onCloseAutoFocus={restore.onCloseAutoFocus}
            aria-describedby={undefined}
            onOpenAutoFocus={(e) => {
              restore.onOpenAutoFocus(e)
              e.preventDefault()
              ;(e.currentTarget as HTMLElement).focus({ preventScroll: true })
            }}
          >
            <motion.div
              className="vs-dialog"
              data-state={task.state}
              initial={animate ? { y: 12, opacity: 0, scale: 0.975 } : false}
              animate={{ y: 0, opacity: 1, scale: 1 }}
              transition={animate ? spring : { duration: 0 }}
            >
              <div className="row gap-3">
                <div className="vs-symbol" aria-hidden="true">
                  {task.state === 'paused' ? <Pause size={21} /> : <FileSearch size={22} />}
                </div>
                <div className="grow min-w-0">
                  <Dialog.Title className="vs-title" aria-live="polite">
                    {title(task)}
                  </Dialog.Title>
                  <div className="vs-method">
                    {scopes[task.mode]} · {task.method || '准备查找'}
                  </div>
                </div>
                <button
                  className="icon-btn"
                  aria-label="最小化到侧栏"
                  title="转入后台 (Esc)"
                  onClick={minimizeSearch}
                >
                  <Minus size={17} />
                </button>
              </div>
              <div className="vs-metrics" data-long={task.examined >= 100000000 || undefined}>
                <div>
                  <small>已检查文件</small>
                  <b>{number(task.examined)}</b>
                </div>
                <div>
                  <small>找到视频</small>
                  <b>{number(task.found)}</b>
                </div>
                <div>
                  <small>视频大小</small>
                  <b>{bytes(task.bytes)}</b>
                </div>
              </div>
              <Rail task={task} />
              <div className="vs-dir">
                <Folder size={14} />
                <bdi className="ellipsis" title={task.folder}>
                  {task.folder || '仅在本机查找，原文件保持不变'}
                </bdi>
              </div>
              <div className="vs-buttons">
                <Controls task={task} />
                <Button onClick={minimizeSearch}>
                  <PanelsTopLeft />
                  转入后台
                </Button>
              </div>
            </motion.div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

export function SearchBar({ resume, onResume }: { resume: Data['catalog']['resume']; onResume: () => void }) {
  const task = useVideoSearch((s) => s.task)
  const active = useVideoSearch((s) => s.active)
  if (!active && resume && task?.state !== 'complete')
    return (
      <div className="vs-bar vs-saved">
        <Check size={15} />
        <span className="ellipsis">
          已保留 {number(resume.found)} 个视频 · 上次检查了 {number(resume.examined)} 个文件
        </span>
        <button className="inline-link" onClick={onResume}>
          继续上次扫描
          <ChevronRight size={14} />
        </button>
      </div>
    )
  if (!active || !task) return null
  return (
    <div className="vs-bar" data-state={task.state}>
      <button type="button" className="vs-expand" onClick={showSearch} aria-label="查看扫描详情">
        {task.state === 'paused' ? <Pause size={16} /> : <ScanLine size={16} />}
        <b>{title(task)}</b>
        <span className="ellipsis">
          已检查 {number(task.examined)} 个文件 · 找到 {number(task.found)} 个视频
        </span>
      </button>
      <div className="vs-buttons">
        <Controls task={task} />
      </div>
      <Rail task={task} />
    </div>
  )
}
