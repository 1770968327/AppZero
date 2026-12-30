import { useId } from 'react'
import { motion, AnimatePresence } from 'motion/react'
import { ArrowUpRight } from 'lucide-react'
import { go, useAZ } from '@/lib/state'
import { useMotionEnabled } from '@/lib/appearance'

// Limit the soft union filter to one small piece of artwork, never the window.
export function LiquidMark({ intro = false }: { intro?: boolean }) {
  const id = useId()
  return (
    <svg aria-hidden="true" className={intro ? 'liquid-mark intro' : 'liquid-mark'} viewBox="0 0 112 42">
      <defs>
        <linearGradient id={id + 'ink'} x1="0" y1=".1" x2="1" y2=".9">
          <stop stopColor="#08cde6" />
          <stop offset=".48" stopColor="var(--shade)" />
          <stop offset="1" stopColor="var(--action)" />
        </linearGradient>
        <filter id={id} x="-20%" y="-25%" width="140%" height="150%" colorInterpolationFilters="sRGB">
          <feGaussianBlur stdDeviation="3.1" />
          <feColorMatrix values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 19 -8" />
        </filter>
      </defs>
      <g filter={'url(#' + id + ')'} fill={'url(#' + id + 'ink)'}>
        <circle cx="56" cy="21" r="12" />
        <circle cx="56" cy="21" r="9" className="liquid-a" />
        <circle cx="56" cy="21" r="8" className="liquid-b" />
      </g>
    </svg>
  )
}

const capsule = { type: 'spring', stiffness: 510, damping: 32, mass: 0.82 } as const
export function WindowActivity() {
  const watching = useAZ((s) => !!s.activeTrace)
  const reading = useAZ((s) => s.refreshing)
  const animate = useMotionEnabled()
  return (
    <div className="window-activity" data-tauri-drag-region>
      <AnimatePresence initial={false}>
        {(reading || watching) && (
          <motion.div
            layout={animate ? 'size' : false}
            className="activity-capsule"
            data-watching={watching || undefined}
            key="window-activity"
            initial={animate ? { opacity: 0, scaleX: 0.44, scaleY: 0.72, y: -3 } : false}
            animate={{ opacity: 1, scaleX: 1, scaleY: 1, y: 0 }}
            exit={{
              opacity: 0,
              scaleX: 0.52,
              scaleY: 0.76,
              y: -2,
              transition: { duration: animate ? 0.15 : 0 },
            }}
            transition={animate ? capsule : { duration: 0 }}
          >
            {watching ? (
              <button className="live-indicator" onClick={() => go('monitor')}>
                <span className="live-dot" />
                正在跟踪
                <ArrowUpRight size={13} aria-hidden />
              </button>
            ) : (
              <div className="activity-read" role="status">
                <LiquidMark />
                正在读取软件清单
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}
