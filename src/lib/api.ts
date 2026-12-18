import { invoke, isTauri, Channel } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import type { RequestParams, Progress } from './types'
export const native = isTauri()
export const win = native ? getCurrentWindow() : null
export const jobId = () => crypto.randomUUID()
export async function call<T>(
  input: RequestParams,
  onProgress?: (progress: Progress) => void,
  token = jobId(),
): Promise<T> {
  const progress = new Channel<Progress>()
  progress.onmessage = (event) => onProgress?.(event)
  return invoke<T>('request', { input, token, progress })
}
export const cancel = (token: string) => invoke<void>('cancel_task', { token })
export async function pick(type: 'folder' | 'setup' | 'me3' | 'app' | 'any' | 'game' | 'cover') {
  if (type === 'game')
    return open({
      multiple: false,
      title: '添加本机游戏',
      filters: [{ name: '游戏程序或快捷方式', extensions: ['exe', 'lnk'] }],
    })
  if (type === 'cover')
    return open({
      multiple: false,
      title: '选择游戏封面',
      filters: [{ name: '封面图片', extensions: ['jpg', 'jpeg', 'png', 'webp'] }],
    })
  if (type === 'folder') return open({ directory: true, multiple: false, title: '选择要检查的文件夹' })
  if (type === 'me3')
    return open({ multiple: false, filters: [{ name: 'Mod Engine 3 配置', extensions: ['me3'] }] })
  if (type === 'setup')
    return open({ multiple: false, filters: [{ name: '安装包', extensions: ['exe', 'msi'] }] })
  if (type === 'app') return open({ multiple: false, filters: [{ name: '应用程序', extensions: ['exe'] }] })
  return open({ multiple: false, title: '选择文件、应用或快捷方式' })
}
