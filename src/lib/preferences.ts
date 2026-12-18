import type { FontOption, Settings } from './types'

const defaults: Settings = {
  fontSize: 14,
  fontHan: 'round',
  fontLatin: 'round',
  typeface: 'round',
  theme: 'light',
  compact: false,
  motion: true,
  ai: false,
  model: '',
  recent: 7,
  themeAccent: 'iris',
}
export const clampSize = (size: number) =>
  Number.isFinite(size) ? Math.min(18, Math.max(12, Math.round(size))) : 14

function name(s: unknown): s is string {
  return typeof s === 'string' && s.trim().length > 0 && s.length <= 128 && !/[\u0000-\u001f"\\]/.test(s)
}
function font(v: unknown): FontOption {
  if (v === 'system') return v
  if (!v || typeof v !== 'object' || !('name' in v) || !name(v.name)) return 'round'
  return { name: v.name, full: 'full' in v && name(v.full) ? v.full : v.name }
}

export function preferences(value: unknown): Settings {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return { ...defaults }
  const v = value as Record<string, unknown>
  return {
    fontSize: typeof v.fontSize === 'number' ? clampSize(v.fontSize) : 14,
    fontHan: font(v.fontHan),
    fontLatin: font(v.fontLatin),
    typeface: v.typeface === 'system' || v.typeface === 'custom' ? v.typeface : 'round',
    theme: v.theme === 'dark' || v.theme === 'system' ? v.theme : 'light',
    compact: v.compact === true,
    motion: v.motion !== false,
    ai: v.ai === true,
    model: typeof v.model === 'string' ? v.model.slice(0, 129) : '',
    recent: typeof v.recent === 'number' && [3, 7, 14, 30, 90].includes(v.recent) ? v.recent : 7,
    themeAccent: v.themeAccent === 'blue' || v.themeAccent === 'lake' ? v.themeAccent : 'iris',
  }
}
export function readSettings(): Settings {
  try {
    return preferences(JSON.parse(localStorage.getItem('appzero:preferences') || '{}'))
  } catch {
    return { ...defaults }
  }
}
