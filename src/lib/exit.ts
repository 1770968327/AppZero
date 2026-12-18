import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { call, win } from './api'
import { ask, fail, get, set, stopMonitor, toast, useAZ } from './state'
import type { Trace } from './types'
import { stopSearchForExit, useVideoSearch } from './videoSearch'

type Block = 'working' | 'tracking' | 'ui'
type State = ReturnType<typeof get>
const busy = (s: State) => Boolean(s.queueRunning || s.busy || s.dialogBusy || s.confirm)

function explain(s: State) {
  if (s.confirm) return '请先确认或取消当前对话框，再退出净空'
  if (s.queueRunning) return '卸载队列尚未结束，请先完成队列或选择“停止后续”'
  if (s.busy?.canceling) return '正在安全停止，请稍后再退出'
  if (s.busy?.cancelable) return '请先点击“停止操作”，待任务停止后再退出'
  return '操作尚未完成，请稍后再退出'
}

// The normal close path belongs to Windows and Tauri. Only guard transient
// renderer work (including a paused queue). Native writes and tracking are
// independently protected even if the renderer is reloaded or loses state.
export function attachExitGuard(stopBackground?: () => Promise<void> | undefined) {
  const window = win
  if (!window) return
  let syncing = Promise.resolve()
  const sync = (value: boolean) => {
    syncing = syncing.then(() => invoke<void>('set_exit_guard', { busy: value })).catch(fail)
    return syncing
  }
  const unsubscribe = useAZ.subscribe((s, previous) => {
    if (busy(s) !== busy(previous)) void sync(busy(s))
  })
  if (busy(get())) void sync(true)

  let prompting = false
  const blocked = listen<Block>('exit-blocked', async ({ payload }) => {
    if (prompting) return
    const s = get()
    if (payload === 'working' && !busy(s) && useVideoSearch.getState().active) {
      prompting = true
      try {
        if (!(await ask('停止查找视频并退出？', '找到的视频和扫描进度会保存，下次可继续。', '保留并退出')))
          return
        if (!(await stopSearchForExit())) return
        await syncing
        if (!busy(get())) {
          prompting = false
          await window.close()
        }
      } catch (error) {
        fail(error)
      } finally {
        prompting = false
      }
      return
    }
    if (payload === 'working' && !busy(s) && !s.activeTrace) {
      const stopping = stopBackground?.()
      if (stopping) {
        prompting = true
        try {
          toast('正在停止视频自动收纳并退出')
          await stopping
          await syncing
          if (!busy(get()) && !get().activeTrace) await window.close()
        } catch (error) {
          fail(error)
        } finally {
          prompting = false
        }
        return
      }
    }
    if (busy(s) || payload === 'working') {
      toast(explain(s), true)
      return
    }
    if (payload === 'ui') {
      // A close can race the last UI update. Clear a stale guard without
      // scheduling an unattended exit after another operation starts.
      await sync(false)
      toast('上一个操作已完成，现在可以退出净空')
      return
    }
    prompting = true
    try {
      if (!s.activeTrace) {
        const trace = await call<Trace | null>({ op: 'status' })
        if (!trace || busy(get())) return
        set({ activeTrace: trace })
      }
      if (!(await ask('结束跟踪并退出？', '将保存当前记录。外部安装程序会继续运行。', '保存并退出'))) return
      if (!(await stopMonitor(true))) return
      await syncing
      if (!busy(get()) && !get().activeTrace) await window.close()
    } catch (error) {
      fail(error)
    } finally {
      prompting = false
    }
  })
  return () => {
    unsubscribe()
    blocked.then((unlisten) => unlisten()).catch(fail)
    if (busy(get())) void sync(false)
  }
}
