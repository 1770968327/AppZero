import { call, cancel, jobId, win } from './api'
import { get, toast, fail } from './state'
import { useVideoSearch } from './videoSearch'
import type { Result } from '@/pages/video/model'

// Tie background checks to the running window. Closing it must not strand a copy.
export function attachVideoTimer() {
  let current: { token: string; done: Promise<void>; stopping: boolean } | undefined
  let lastError = ''
  const tick = () => {
    const s = get()
    if (
      !win ||
      current ||
      useVideoSearch.getState().active ||
      s.busy ||
      s.dialogBusy ||
      s.confirm ||
      s.queueRunning ||
      s.activeTrace ||
      document.querySelector('[role=dialog],[role=alertdialog],[role=menu],.vm-batch')
    )
      return
    const token = jobId()
    const done = call<Result | null>({ op: 'videoTick' }, undefined, token)
      .then((result) => {
        lastError = ''
        if (!result || current?.stopping) return
        if (result.updated || result.success || result.issues?.length) {
          window.dispatchEvent(new Event('video-refreshed'))
          if (result.issues?.length)
            toast('已自动收纳 ' + result.success + ' 个视频，部分未完成，请检查目标目录', true)
          else if (result.success) toast('已自动收纳 ' + result.success + ' 个视频')
        }
      })
      .catch((e) => {
        if (current?.stopping || String(e) === lastError || String(e).includes('正在处理其他操作')) return
        lastError = String(e)
        if (get().page === 'videos') fail(e)
        else toast('自动收纳暂未完成，请在视频管理中核对收纳目录和磁盘空间', true)
      })
      .finally(() => {
        current = undefined
      })
    current = { token, done, stopping: false }
  }
  const interval = win ? window.setInterval(tick, 60000) : undefined
  const stop = () => {
    if (!current) return
    current.stopping = true
    void cancel(current.token).catch(fail)
    return current.done
  }
  return {
    stop,
    detach: () => {
      window.clearInterval(interval)
      void stop()
    },
  }
}
