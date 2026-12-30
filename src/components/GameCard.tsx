import { memo, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { motion, MotionConfig, useSpring, type MotionStyle } from 'motion/react'
import { ChevronRight, Gamepad2, Star } from 'lucide-react'
import { call } from '@/lib/api'
import { type Game, type Art, gameHue, gameName } from '@/lib/games'
import { defaultTones, sampleCover, type GameFrame, type CoverTones } from '@/lib/gameFrame'
import { cn } from '@/lib/utils'
import { trackCard } from './gameTilt'
import { gamePress, tapSpring } from './gameMotion'

// Keep IPC and image decodes bounded during a fast scroll. Reuse recent covers
// in the drawer; never put large poster data in localStorage.
type Receive = (art: Art | null) => void
const pending = new Map<string, Set<Receive>>()
type CachedArt = { key: string; art: Art | null }
const cache = new Map<string, CachedArt>()
const queue = new Map<string, () => void>()
let active = 0
let memory = 0
function lookup(slot: string, key: string, id: string, hero: boolean, receive: Receive) {
  const cached = cache.get(slot)
  if (cached?.key === key) {
    cache.delete(slot)
    cache.set(slot, cached)
    receive(cached.art)
    return
  }
  const existing = pending.get(key)
  const readers = existing ?? new Set<Receive>()
  readers.add(receive)
  if (!existing) {
    pending.set(key, readers)
    const start = async () => {
      queue.delete(key)
      active++
      let art: Art | null = null
      try {
        // Keep only the last poster and hero per game, across page visits.
        // Revalidate before displaying, retaining the previous cover tones
        // and skipping the base64 payload when the native copy is identical.
        const previous = cache.get(slot)?.art
        const result = await call<Art | null | 'unchanged'>({
          op: 'gameArt',
          id,
          mode: hero ? 'hero' : 'poster',
          extra: previous?.cacheTag,
        })
        art = result === 'unchanged' ? (previous ?? null) : result
        if (readers.size) {
          memory -= cache.get(slot)?.art?.src.length ?? 0
          cache.delete(slot)
          cache.set(slot, { key, art })
          memory += art?.src.length ?? 0
          while (cache.size > 100 || memory > 28_000_000) {
            const oldest = cache.keys().next().value!
            memory -= cache.get(oldest)?.art?.src.length ?? 0
            cache.delete(oldest)
          }
        }
      } catch {
        // Show the offline print but leave transient errors eligible for retry.
      } finally {
        active--
        pending.delete(key)
        queue.values().next().value?.()
      }
      readers.forEach((read) => read(art))
    }
    if (active < 4) void start()
    else queue.set(key, start)
  }
  // Scrolling through a large catalogue should not keep a queue of posters
  // nobody can see. Keep shared requests while the drawer/preview needs them.
  return () => {
    readers.delete(receive)
    if (!readers.size && queue.delete(key)) pending.delete(key)
  }
}
export function useGameArt(game: Game, version: string, hero = false, visible = true) {
  const slot = (hero ? 'hero:' : 'poster:') + game.id
  const key = slot + ':' + version
  const [loaded, setLoaded] = useState<CachedArt>()
  useEffect(() => {
    if (!visible) {
      setLoaded(undefined)
      return
    }
    return lookup(slot, key, game.id, hero, (art) => setLoaded({ key, art }))
  }, [game.id, visible, hero, key, slot])
  // A newly opened detail can paint the very same poster before the first effect.
  const entry = loaded?.key === key ? loaded : cache.get(slot)
  return visible && entry?.key === key ? entry.art : undefined
}

// Use the actual scroller for the prefetch margin. A nested overflow clip
// otherwise cuts off the viewport observer before its margin can take effect.
const watched = new WeakMap<Element, (visible: boolean) => void>()
const observers = new WeakMap<Element, IntersectionObserver>()
function watchCover(tile: HTMLElement, show: (visible: boolean) => void) {
  const root = tile.closest('.game-scroll')
  const scope = root ?? document.documentElement
  let observer = observers.get(scope)
  if (!observer) {
    observer = new IntersectionObserver(
      (entries) => entries.forEach(({ target, isIntersecting }) => watched.get(target)?.(isIntersecting)),
      { root, rootMargin: '320px 0px' },
    )
    observers.set(scope, observer)
  }
  watched.set(tile, show)
  observer.observe(tile)
  return () => {
    observer.unobserve(tile)
    watched.delete(tile)
  }
}

// Only a confirmed change can fire the pulse. Already-pinned games stay still
// when opening the library or switching filters.
export function FavoriteStar({ active, size, enabled }: { active: boolean; size: number; enabled: boolean }) {
  const previous = useRef(active)
  const [pulse, flash] = useState(false)
  useEffect(() => {
    flash(enabled && active && !previous.current)
    previous.current = active
  }, [active, enabled])
  return (
    <>
      <Star size={size} fill={active ? 'currentColor' : 'none'} />
      {pulse && <span className="game-star-burst" aria-hidden onAnimationEnd={() => flash(false)} />}
    </>
  )
}

export function Foil({
  title,
  icon,
  tint,
  banner,
}: {
  title?: string
  icon?: Art
  tint?: (colors: CoverTones) => void
  banner?: boolean
}) {
  const [broken, setBroken] = useState('')
  const [colors, setColors] = useState<CoverTones>()
  const showIcon = icon && icon.src !== broken
  const nativeSize = Math.max(icon?.width ?? 0, icon?.height ?? 0) / Math.max(1, window.devicePixelRatio)
  const letter = title && Array.from(title)[0]?.toUpperCase()
  return (
    <span
      className={cn('foil-art', title && !banner && 'foil-print')}
      style={
        showIcon && colors ? ({ '--tone': colors.hue, '--tone2': colors.accent } as CSSProperties) : undefined
      }
      aria-hidden
    >
      <span className="foil-orbits" />
      {showIcon ? (
        <span className={cn('foil-medal', nativeSize < 64 && 'foil-mini')}>
          <img
            className="foil-icon"
            src={icon.src}
            alt=""
            draggable={false}
            style={{ maxWidth: nativeSize, maxHeight: nativeSize }}
            onError={() => setBroken(icon.src)}
            onLoad={(e) => {
              const tones = sampleCover(icon, e.currentTarget)
              setColors(tones)
              tint?.(tones)
            }}
          />
        </span>
      ) : letter ? (
        <span className="foil-letter">{letter}</span>
      ) : (
        <Gamepad2 className="foil-symbol" strokeWidth={1.55} />
      )}
      <span className="foil-glint" />
      {title && !banner && <span className="foil-title">{title}</span>}
    </span>
  )
}

// Only the nearby faces need a spring, gesture handlers and the foil layers.
// The outer tile stays in the grid so reorder measurements remain stable.
function GameFace({
  reduce,
  label,
  open,
  children,
}: {
  reduce: boolean
  label: string
  open: () => void
  children: ReactNode
}) {
  const pressure = useSpring(1, tapSpring)
  const release = () => pressure.set(1)
  return (
    <motion.div className="game-face" style={reduce ? undefined : ({ '--press': pressure } as MotionStyle)}>
      <motion.button
        type="button"
        className="game-open"
        onTapStart={reduce ? undefined : () => pressure.set(0.957)}
        onTap={release}
        onTapCancel={release}
        onBlur={release}
        onClick={open}
        aria-label={label}
      >
        {children}
      </motion.button>
    </motion.div>
  )
}

export const GameCard = memo(function GameCard({
  game,
  version,
  open,
  star,
  selected,
  reduce,
  frame,
  preview = false,
}: {
  game: Game
  version: string
  open: (id: string) => void
  star?: (game: Game) => void
  selected: boolean
  reduce: boolean
  frame: GameFrame
  preview?: boolean
}) {
  const name = gameName(game)
  const item = useRef<HTMLDivElement>(null)
  const [near, show] = useState(false)
  const [focused, hold] = useState(false)
  const visible = near || selected || focused || preview
  const pendingFocus = useRef<string | null>(null)
  const [sample, setSample] = useState<{ version: string; tones: CoverTones }>()
  const tint = (tones: CoverTones) => setSample({ version, tones })
  const [failed, broken] = useState('')
  const art = useGameArt(game, version, false, visible)
  const tones = visible
    ? sample?.version === version && failed !== version
      ? sample.tones
      : defaultTones(gameHue(game.id))
    : undefined
  const tracking = !reduce && (frame.tilt || frame.shimmer)
  const favorite = game.prefs.favorite
  const label = (preview ? '预览封面 ' : '查看游戏 ') + name
  const starLabel = (favorite ? '取消收藏 ' : '收藏 ') + name
  const view = () => open(game.id)
  useEffect(() => watchCover(item.current!, show), [])
  useLayoutEffect(() => {
    if (!visible || !pendingFocus.current) return
    const selector = pendingFocus.current
    pendingFocus.current = null
    item.current?.querySelector<HTMLButtonElement>(selector)?.focus({ preventScroll: true })
  }, [visible])
  useEffect(() => {
    if (visible && tracking && item.current) return trackCard(item.current)
  }, [visible, tracking])
  return (
    <div
      ref={item}
      onFocusCapture={(event) => {
        if (!visible)
          pendingFocus.current = event.target.classList.contains('game-star') ? '.game-star' : '.game-open'
        hold(true)
      }}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) hold(false)
      }}
      className={cn('game-tile', selected && 'is-selected', favorite && 'is-favorite')}
      data-game-id={game.id}
      data-near={visible || undefined}
      data-frame={frame.mode}
      data-no-tilt={!frame.tilt || undefined}
      data-no-shimmer={!frame.shimmer || undefined}
      style={
        tones &&
        ({
          '--tone': tones.hue,
          '--tone2': tones.accent,
          '--frame-sat': tones.saturation + '%',
          '--glow': frame.ambient ? frame.strength / 60 : 0,
          '--shine': frame.strength / 60,
        } as CSSProperties)
      }
    >
      {!visible ? (
        <>
          <div className="game-face">
            <button type="button" className="game-open" aria-label={label} onClick={view} />
          </div>
          {star && (
            <button
              type="button"
              className="game-star"
              aria-pressed={favorite}
              aria-label={starLabel}
              onClick={() => star(game)}
            />
          )}
          <button type="button" className="game-caption" tabIndex={-1} title={name} onClick={view}>
            {name}
          </button>
        </>
      ) : (
        <MotionConfig reducedMotion={reduce ? 'always' : 'never'}>
          <GameFace label={label} open={view} reduce={reduce}>
            <span className="game-print" data-waiting={art === undefined ? '' : undefined}>
              {art !== undefined &&
                (art && !art.icon && failed !== version ? (
                  <span className={art.layout === 'wide' ? 'game-wide' : 'game-poster'}>
                    {art.layout === 'wide' && (
                      <img className="game-extend" src={art.src} alt="" draggable={false} />
                    )}
                    <img
                      className="game-picture"
                      data-loaded={sample?.version === version || undefined}
                      src={art.src}
                      alt=""
                      draggable={false}
                      decoding="async"
                      onLoad={(e) => tint(sampleCover(art, e.currentTarget))}
                      onError={() => broken(version)}
                    />
                    {art.layout === 'wide' && <span className="foil-title">{name}</span>}
                  </span>
                ) : (
                  <Foil title={name} icon={art?.icon ? art : undefined} tint={tint} />
                ))}
              <span className="game-glass" />
              <span className="game-shimmer">
                <span className="game-sweep" />
              </span>
            </span>
            <span className="game-rim" />
            <svg className="game-gild" aria-hidden="true" fill="none">
              <rect pathLength="100" stroke="var(--trail)" strokeDasharray="0 31 19 0" />
              <rect pathLength="100" stroke="var(--flare)" strokeDasharray="0 38 12 0" />
              <rect pathLength="100" stroke="var(--pearl)" strokeDasharray="0 44 6 0" />
              <rect pathLength="100" stroke="#fff" strokeDasharray="0 48 2 0" />
            </svg>
            <span className="game-sparks">
              <i />
              <i />
              <i />
            </span>
            {!preview && (
              <span className="game-view">
                查看详情 <ChevronRight size={14} />
              </span>
            )}
          </GameFace>
          {/* Keep the hit target on the stationary tile while the print tilts underneath. */}
          {star && (
            <motion.button
              type="button"
              className="game-star"
              whileHover={reduce ? undefined : 'hover'}
              whileTap={reduce ? undefined : 'down'}
              aria-pressed={favorite}
              aria-label={starLabel}
              onClick={() => star(game)}
            >
              <motion.span
                className="game-star-mark"
                variants={{ hover: { scale: 1.13, rotate: -9 }, down: { scale: 0.76, rotate: 5 } }}
                transition={tapSpring}
              >
                <FavoriteStar size={16} active={favorite} enabled={!reduce} />
              </motion.span>
            </motion.button>
          )}
          <motion.button
            type="button"
            className="game-caption"
            tabIndex={-1}
            title={name}
            onClick={view}
            {...gamePress(!reduce, 'caption')}
          >
            {name}
          </motion.button>
        </MotionConfig>
      )}
    </div>
  )
})
