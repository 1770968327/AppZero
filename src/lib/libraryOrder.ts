import type { AppInfo } from './types'

export const orderColumns = ['name', 'bytes', 'version', 'installed'] as const
type Column = (typeof orderColumns)[number]
export type AppOrder = ReadonlyArray<{ id: Column; desc: boolean }>

// Shift adds/toggles a secondary column. A click on the last key reverses
// that key, while a click on another column switches back to a single key.
export function toggleOrder(order: AppOrder, id: Column, shift: boolean, empty: boolean): AppOrder {
  const current = order.find((part) => part.id === id)
  const desc = current ? !current.desc : empty || id === 'bytes' || id === 'installed'
  const next = { id, desc }
  if (!shift && order.at(-1)?.id !== id) return [next]
  if (!current) return [...order, next]
  return order.map((part) => (part === current ? next : part))
}

const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })
function compare(a: AppInfo, b: AppInfo, id: Column) {
  if (id === 'name' || id === 'version') return collator.compare(a[id], b[id])
  // Native installation dates are empty or zero-padded YYYY-MM-DD.
  const left = a[id],
    right = b[id]
  if (left === right) return 0
  return left < right ? -1 : 1
}

// The inventory is replaced on refresh. Keep just its current order, reusing
// the same app objects across searches, category switches and page remounts.
const sorted = new WeakMap<AppInfo[], { order: AppOrder; rows: AppInfo[] }>()

export function orderedApps(apps: AppInfo[], order: AppOrder) {
  const previous = sorted.get(apps)
  if (previous?.order === order) return previous.rows
  const rows = apps.slice().sort((a, b) => {
    for (const { id, desc } of order) {
      const delta = compare(a, b, id)
      if (delta !== 0) return desc ? -delta : delta
    }
    return 0
  })
  sorted.set(apps, { order, rows })
  return rows
}
