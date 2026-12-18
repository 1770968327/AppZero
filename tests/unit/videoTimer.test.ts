import { afterEach, beforeEach, describe, it, expect, vi } from 'vitest'
import { attachVideoTimer } from '@/lib/videoTimer'
import { attachExitGuard } from '@/lib/exit'

const fake = vi.hoisted(() => ({
  call: vi.fn(),
  cancel: vi.fn(async () => {}),
  close: vi.fn(async () => {}),
  blocked: vi.fn(),
  dispatch: vi.fn(),
  toast: vi.fn(),
  fail: vi.fn(),
  modal: vi.fn(),
  state: { busy: false, activeTrace: false, page: 'videos' },
}))
vi.mock('@/lib/api', () => ({
  win: { close: fake.close },
  jobId: () => 'video-job',
  call: fake.call,
  cancel: fake.cancel,
}))
vi.mock('@/lib/state', () => ({
  get: () => fake.state,
  useAZ: { subscribe: () => () => {} },
  toast: fake.toast,
  fail: fake.fail,
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => {}) }))
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (_: string, listener: () => void) => {
    fake.blocked.mockImplementation(listener)
    return () => {}
  },
}))
beforeEach(() => {
  vi.clearAllMocks()
  vi.useFakeTimers()
  vi.stubGlobal('window', { setInterval, clearInterval, dispatchEvent: fake.dispatch })
  vi.stubGlobal('document', { querySelector: fake.modal })
  fake.state.busy = false
  fake.state.activeTrace = false
  fake.modal.mockReturnValue(null)
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

describe('video auto-archive timer', () => {
  it('defers to foreground activity and refreshes only when a file changed', async () => {
    fake.call.mockResolvedValueOnce(null).mockResolvedValueOnce({ success: 1 })
    const timer = attachVideoTimer()
    fake.state.busy = true
    await vi.advanceTimersByTimeAsync(60000)
    fake.state.busy = false
    fake.state.activeTrace = true
    await vi.advanceTimersByTimeAsync(60000)
    fake.state.activeTrace = false
    fake.modal.mockReturnValue({})
    await vi.advanceTimersByTimeAsync(60000)
    expect(fake.call).not.toHaveBeenCalled()
    fake.modal.mockReturnValue(null)
    await vi.advanceTimersByTimeAsync(60000)
    expect(fake.dispatch).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(60000)
    expect(fake.dispatch).toHaveBeenCalledTimes(1)
    expect(fake.toast).toHaveBeenCalledWith('已自动收纳 1 个视频')
    timer.detach()
    await vi.advanceTimersByTimeAsync(60000)
    expect(fake.call).toHaveBeenCalledTimes(2)
  })
  it('stops only the running background check and waits for it before closing', async () => {
    let finish!: () => void
    fake.call.mockReturnValueOnce(
      new Promise<void>((r) => {
        finish = r
      }),
    )
    const timer = attachVideoTimer()
    const detach = attachExitGuard(timer.stop)
    await vi.advanceTimersByTimeAsync(180000)
    expect(fake.call).toHaveBeenCalledTimes(1)
    const closing = fake.blocked({ payload: 'working' })
    expect(fake.cancel).toHaveBeenCalledWith('video-job')
    expect(fake.close).not.toHaveBeenCalled()
    finish()
    await closing
    expect(fake.close).toHaveBeenCalledTimes(1)
    timer.detach()
    detach?.()
  })
  it('never closes over a new foreground operation', async () => {
    let finish!: () => void
    fake.call.mockReturnValueOnce(
      new Promise<void>((r) => {
        finish = r
      }),
    )
    const timer = attachVideoTimer()
    const detach = attachExitGuard(timer.stop)
    await vi.advanceTimersByTimeAsync(60000)
    const closing = fake.blocked({ payload: 'working' })
    fake.state.busy = true
    finish()
    await closing
    expect(fake.close).not.toHaveBeenCalled()
    fake.state.busy = false
    timer.detach()
    detach?.()
  })
})
