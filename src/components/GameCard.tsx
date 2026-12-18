import { useEffect, useRef, useState, type CSSProperties } from 'react'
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
const pending = new Map<string, Promise<Art | null>>()
const cache = new Map<string, Art | null>()
const queue: (() => void)[] = []
let active = 0
let memory = 0
function lookup(key: string, id: string, hero: boolean) {
  if (cache.has(key)) return Promise.resolve(cache.get(key)!)
  const existing = pending.get(key)
  if (existing) return existing
  const task = new Promise<Art | null>((resolve) => {
    const start = () => {
      active++
      call<Art | null>({ op: 'gameArt', id, mode: hero ? 'hero' : 'poster' })
        .then((art) => {
          cache.set(key, art)
          memory += art?.src.length ?? 0
          while (cache.size > 100 || memory > 28_000_000) {
            const oldest = cache.keys().next().value!
            memory -= cache.get(oldest)?.src.length ?? 0
            cache.delete(oldest)
          }
          resolve(art)
        })
        .catch(() => resolve(null))
        .finally(() => {
          active--
          pending.delete(key)
          queue.shift()?.()
        })
    }
    if (active < 4) start()
    else queue.push(start)
  })
  pending.set(key, task)
  return task
}
export function useGameArt(game: Game, version: string, hero = false, visible = true) {
  const key = game.id + ':' + version + (hero ? ':hero' : '')
  const [loaded, setLoaded] = useState<{ key: string; art: Art | null }>()
  useEffect(() => {
    if (!visible) {
      setLoaded(undefined)
      return
    }
    let current = true
    lookup(key, game.id, hero).then((art) => {
      if (current) setLoaded({ key, art })
    })
    return () => {
      current = false
    }
  }, [game.id, visible, hero, key])
  // A newly opened detail can paint the very same poster before the first effect.
  return visible ? (loaded?.key === key ? loaded.art : (cache.get(key) ?? null)) : null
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

export function GameCard({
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
  open: () => void
  star?: () => void
  selected: boolean
  reduce: boolean
  frame: GameFrame
  preview?: boolean
}) {
  const name = gameName(game)
  const item = useRef<HTMLDivElement>(null)
  const [visible, show] = useState(false)
  const hue = gameHue(game.id)
  const [sample, setSample] = useState<{ version: string; tones: CoverTones }>()
  const tint = (tones: CoverTones) => setSample({ version, tones })
  const [failed, broken] = useState('')
  const art = useGameArt(game, version, false, visible)
  const tones = sample?.version === version && failed !== version ? sample.tones : defaultTones(hue)
  const tracking = !reduce && (frame.tilt || frame.shimmer)
  const favorite = game.prefs.favorite
  // The face's transform belongs to the tilt spring. Press its whole surface
  // with independent CSS scale, including the rim, thickness and shadow.
  const pressure = useSpring(1, tapSpring)
  const release = () => pressure.set(1)
  useEffect(() => {
    const watch = new IntersectionObserver(([entry]) => show(entry.isIntersecting), {
      rootMargin: '320px 0px',
    })
    watch.observe(item.current!)
    return () => watch.disconnect()
  }, [])
  useEffect(() => {
    if (visible && tracking && item.current) return trackCard(item.current)
  }, [visible, tracking])
  return (
    <div
      ref={item}
      className={cn('game-tile', selected && 'is-selected', favorite && 'is-favorite')}
      data-game-id={game.id}
      data-frame={frame.mode}
      data-no-tilt={!frame.tilt || undefined}
      data-no-shimmer={!frame.shimmer || undefined}
      style={
        {
          '--tone': tones.hue,
          '--tone2': tones.accent,
          '--frame-sat': tones.saturation + '%',
          '--glow': frame.ambient ? frame.strength / 60 : 0,
          '--shine': frame.strength / 60,
        } as CSSProperties
      }
    >
      <MotionConfig reducedMotion={reduce ? 'always' : 'never'}>
        <motion.div
          className="game-face"
          style={reduce ? undefined : ({ '--press': pressure } as MotionStyle)}
        >
          <motion.button
            type="button"
            className="game-open"
            onTapStart={reduce ? undefined : () => pressure.set(0.957)}
            onTap={release}
            onTapCancel={release}
            onBlur={release}
            onClick={open}
            aria-label={(preview ? '预览封面 ' : '查看游戏 ') + name}
          >
            <span className="game-print">
              {visible &&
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
          </motion.button>
          {star && (
            <motion.button
              className="game-star"
              whileHover={reduce ? undefined : 'hover'}
              whileTap={reduce ? undefined : 'down'}
              aria-pressed={favorite}
              aria-label={(favorite ? '取消收藏 ' : '收藏 ') + name}
              onClick={star}
            >
              <motion.span
                className="game-star-mark"
                variants={{ hover: { scale: 1.13, rotate: -9 }, down: { scale: 0.76, rotate: 5 } }}
                transition={tapSpring}
              >
                <Star size={16} fill={favorite ? 'currentColor' : 'none'} />
              </motion.span>
            </motion.button>
          )}
        </motion.div>
        <motion.button
          type="button"
          className="game-caption"
          tabIndex={-1}
          title={name}
          onClick={open}
          {...gamePress(!reduce, 'caption')}
        >
          {name}
        </motion.button>
      </MotionConfig>
    </div>
  )
}
