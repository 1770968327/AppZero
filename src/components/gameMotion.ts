import { useCallback, useLayoutEffect, useRef, type RefObject } from 'react'
import type { Game } from '@/lib/games'

const presses = {
  caption: { scale: 0.958 },
  icon: { scale: 0.8 },
  action: { scale: 0.958, y: 1 },
  row: { scale: 0.981, x: 2 },
}

export const tapSpring = { type: 'spring', stiffness: 680, damping: 32, mass: 0.56 } as const
export const maxFavoriteMoveMs = 460

export function gamePress(enabled: boolean, type: keyof typeof presses) {
  if (!enabled) return {}
  return {
    whileTap: presses[type],
    whileHover: type === 'action' ? { y: -1.5 } : type === 'icon' ? { scale: 1.09 } : undefined,
    transition: tapSpring,
  }
}

// Measure only for a committed favorite edit. The grid owns the translation;
// the inner face keeps its independent pointer tilt, shine and press spring.
export function useFavoriteMotion(wall: RefObject<HTMLDivElement | null>, games: Game[], enabled: boolean) {
  const pending = useRef<{ id: string; boxes: Map<HTMLElement, DOMRect> } | null>(null)
  const running = useRef(new Map<HTMLElement, Animation>())

  useLayoutEffect(() => {
    const change = pending.current
    pending.current = null
    const scroll = wall.current
    if (!enabled || !scroll || !change) return
    const viewport = scroll.getBoundingClientRect()
    const visible = (box: DOMRect) => box.bottom > viewport.top && box.top < viewport.bottom
    const moves = []
    for (const [tile, from] of change.boxes) {
      if (!tile.isConnected) continue
      const to = tile.getBoundingClientRect()
      if (!visible(from) && !visible(to)) continue
      const x = from.left - to.left
      const y = from.top - to.top
      if (Math.abs(x) + Math.abs(y) < 0.5) continue
      moves.push({ tile, x, y, primary: tile.dataset.gameId === change.id })
    }
    const animations = running.current
    for (const { tile, x, y, primary } of moves) {
      const distance = Math.hypot(x, y)
      const duration = Math.min(maxFavoriteMoveMs, 285 + distance * 0.22)
      tile.dataset.reordering = primary ? 'favorite' : 'shift'
      const animation = tile.animate(
        [
          { transform: `translate3d(${x}px, ${y}px, 0)` },
          ...(primary ? [{ transform: `translate3d(${x / 2}px, ${y / 2 - 9}px, 0) scale(1.025)` }] : []),
          { transform: 'translate3d(0,0,0)' },
        ],
        {
          duration: primary ? duration : Math.min(325, duration - 40),
          easing: 'cubic-bezier(0.25, 0.09, 0.22, 1)',
        },
      )
      animations.set(tile, animation)
      animation.onfinish = () => {
        if (animations.get(tile) !== animation) return
        delete tile.dataset.reordering
        animations.delete(tile)
      }
    }
    return () => {
      for (const [tile, animation] of animations) {
        animation.cancel()
        delete tile.dataset.reordering
      }
      animations.clear()
    }
  }, [games, enabled, wall])

  return useCallback(
    (id: string) => {
      if (!enabled || !wall.current) return
      // Snapshot the *current* on-screen positions, including unfinished moves,
      // so a second click can reverse the direction without snapping.
      const boxes = new Map<HTMLElement, DOMRect>()
      // Pinning shifts neighbors by one place. The same preload margin that
      // surrounds the shelf covers those neighbors without measuring the library.
      for (const tile of wall.current.querySelectorAll<HTMLElement>(
        '.game-tile:is([data-near], .is-selected)',
      )) {
        boxes.set(tile, tile.getBoundingClientRect())
      }
      pending.current = { id, boxes }
    },
    [enabled, wall],
  )
}
