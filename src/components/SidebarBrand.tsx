import { motion, useReducedMotion } from 'motion/react'
import { useAZ } from '@/lib/state'
import { logo, spring } from './common'

export function SidebarBrand() {
  const reduced = useReducedMotion()
  const animated = useAZ((s) => s.settings.motion) && !reduced
  return (
    <motion.div
      className="logo-brand"
      title="AppZero · 轻卸"
      data-tauri-drag-region
      whileHover={animated ? 'hover' : undefined}
    >
      <span className="brand-sky" aria-hidden="true">
        <motion.span
          className="brand-orbits"
          initial={{ transform: 'rotate(0deg)' }}
          animate={
            animated
              ? { transform: ['rotate(0deg)', 'rotate(-3deg)', 'rotate(3deg)', 'rotate(0deg)'] }
              : { transform: 'rotate(0deg)' }
          }
          transition={
            animated
              ? {
                  duration: 12,
                  times: [0, 0.25, 0.75, 1],
                  ease: ['easeOut', 'easeInOut', 'easeIn'],
                  repeat: Infinity,
                }
              : { duration: 0 }
          }
        >
          {[3.6, 4.8].map((duration) => (
            <motion.span
              key={duration}
              className="brand-star"
              animate={{ opacity: animated ? [1, 0.62, 1] : 1 }}
              transition={animated ? { duration, ease: 'easeInOut', repeat: Infinity } : { duration: 0 }}
            />
          ))}
        </motion.span>
        <motion.img
          src={logo}
          alt=""
          draggable={false}
          initial={animated ? { rotate: -12, scale: 0.88 } : false}
          animate={{ rotate: 0, scale: 1 }}
          variants={{ hover: { rotate: 8, scale: 1.06 } }}
          transition={animated ? { ...spring, damping: 23 } : { duration: 0 }}
        />
      </span>
      <span className="brand-word">
        App<span>Zero</span>
      </span>
    </motion.div>
  )
}
