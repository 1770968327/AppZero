import { invoke } from '@tauri-apps/api/core'

export type Mode = 'install' | 'repair' | 'update' | 'newer'
export type Action = 'install' | 'repair' | 'update' | 'remove'
export interface Settings {
  version: string
  bytes: number
  operation: Mode
  previous: string | null
  folder: string
  free: number
  desktop: boolean
  menu: boolean
  desktopBlocked: boolean
  menuBlocked: boolean
  issue: string | null
  lab: boolean
}

export const names = {
  install: '安装',
  repair: '修复',
  update: '更新',
  remove: '卸载',
  newer: '已安装新版',
} as const
export const stages = ['check', 'prepare', 'files', 'shortcuts', 'commit', 'verify']
export const steps = [
  '核对安装信息',
  '准备安装目录',
  '写入程序文件',
  '登记应用和快捷方式',
  '应用更改',
  '校验安装结果',
]
export const removingSteps = [
  '核对卸载信息',
  '检查已安装的文件',
  '移除程序文件',
  '移除应用快捷方式',
  '应用更改',
  '核对卸载结果',
]

export function formatBytes(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024
    i++
  }
  return bytes.toFixed(i > 1 ? 1 : 0) + ' ' + units[i]
}

export function request(area: 'read_setup' | 'inspect_folder' | 'choose_folder') {
  return invoke<Settings | null>(area)
}
export function transact(s: Settings, operation: Action) {
  return invoke<boolean>('apply_setup', {
    plan: { operation, folder: s.folder, previous: s.previous, menu: s.menu, desktop: s.desktop },
  })
}
