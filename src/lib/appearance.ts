import { flushSync } from 'react-dom'
import { get, prefs, useAZ } from './state'
import type { Settings } from './types'
import { finishThemeChange, withMirrorTheme } from './mirrorTheme'
import { mediaPreference, useReducedMotion } from './media'

const dark = mediaPreference('(prefers-color-scheme: dark)')
export function useMotionEnabled() {
  const enabled = useAZ((state) => state.settings.motion)
  const reduced = useReducedMotion()
  return enabled && !reduced
}
export function useDarkMode(theme: Settings['theme']) {
  const system = dark.useMatch()
  return theme === 'dark' || (theme === 'system' && system)
}
function resolved(theme: Settings['theme']) {
  return theme === 'system' ? dark.value() : theme === 'dark'
}
export function toggleTheme(origin: Element) {
  finishThemeChange()
  selectTheme(resolved(get().settings.theme) ? 'light' : 'dark', origin)
}
export function selectTheme(theme: Settings['theme'], origin: Element) {
  finishThemeChange()
  const current = get().settings.theme
  if (current === theme) return
  if (resolved(current) === resolved(theme)) return prefs({ theme })
  withMirrorTheme(() => flushSync(() => prefs({ theme })), origin)
}
