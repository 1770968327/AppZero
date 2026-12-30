import { useSyncExternalStore } from 'react'

// The system setting can change while either desktop window is open.
export function mediaPreference(query: string) {
  const media = window.matchMedia(query)
  const listen = (change: () => void) => {
    media.addEventListener('change', change)
    return () => media.removeEventListener('change', change)
  }
  const value = () => media.matches
  return { value, useMatch: () => useSyncExternalStore(listen, value) }
}

export const useReducedMotion = mediaPreference('(prefers-reduced-motion: reduce)').useMatch
