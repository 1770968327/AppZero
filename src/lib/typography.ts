import { useLayoutEffect } from 'react'
import { prefs, toast } from './state'
import type { FontOption, Settings } from './types'

import { clampSize } from './preferences'
export { clampSize } from './preferences'
export const resetTypography = () =>
  prefs({ typeface: 'round', fontSize: 14, fontHan: 'round', fontLatin: 'round' })
export const choiceName = (face: FontOption) => (typeof face === 'string' ? face : face.name)
const latinRange = 'U+0000-024F,U+1E00-1EFF,U+20A0-20CF'
const empty = () => {}
const fallbackHan = '"Microsoft YaHei UI","Microsoft YaHei",sans-serif'
function systemName(name: string) {
  if (typeof name !== 'string' || !name || name.length > 128 || /[\u0000-\u001f"\\]/.test(name)) return ''
  return 'local(' + JSON.stringify(name) + ')'
}
function useChoice(face: FontOption, latin: boolean) {
  useLayoutEffect(() => {
    const root = document.documentElement
    const style = latin ? '--selected-latin' : '--selected-han'
    const standard = latin ? '"Segoe UI",AZWestern' : fallbackHan
    const round = latin ? 'AZWestern' : 'AZRound,' + fallbackHan
    root.style.setProperty(style, face === 'system' ? standard : round)
    if (!face || typeof face !== 'object') return empty
    const local = [systemName(face.full), systemName(face.name)].filter(Boolean)
    if (!local.length) return empty
    let dead = false
    const family = latin ? 'AZLocalLatin' : 'AZLocalHan'
    const font = new FontFace(
      family,
      [...new Set(local)].join(','),
      latin ? { unicodeRange: latinRange } : {},
    )
    font
      .load()
      .then((loaded) => {
        if (dead) return
        document.fonts.add(loaded)
        root.style.setProperty(style, family + ',' + round)
      })
      .catch(() => {
        if (!dead) toast('无法使用 ' + face.name + '，已回退至净空圆', true)
      })
    return () => {
      dead = true
      document.fonts.delete(font)
    }
  }, [face, latin])
}
export function useTypography(s: Settings) {
  const custom = s.typeface === 'custom'
  useChoice(custom ? s.fontLatin : 'round', true)
  useChoice(custom ? s.fontHan : 'round', false)
  useLayoutEffect(() => {
    const root = document.documentElement
    const size = clampSize(s.fontSize)
    root.dataset.typeface = s.typeface
    root.dataset.size = String(size)
    root.classList.toggle('large-text', size >= 16)
    root.classList.toggle('xl-text', size >= 17)
    root.style.setProperty('--az-scale', String(size / 14))
  }, [s.fontSize, s.typeface])
}
