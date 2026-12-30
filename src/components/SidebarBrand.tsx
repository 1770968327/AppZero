import { motion } from 'motion/react'
import { useState } from 'react'
import { useMotionEnabled } from '@/lib/appearance'
import { LiquidMark } from './Activity'
import { logo, spring } from './common'

export function SidebarBrand() {
  const animated = useMotionEnabled()
  const [arriving, setArriving] = useState(animated)
  return (
    <motion.div
      className="logo-brand"
      title="AppZero · 轻卸"
      data-tauri-drag-region
      data-arriving={(arriving && animated) || undefined}
      whileHover={animated ? 'hover' : undefined}
    >
      <span className="brand-sky" aria-hidden="true">
        {arriving && animated && <LiquidMark intro />}
        <motion.span
          className="brand-orbits"
          initial={animated ? { rotate: -15, opacity: 0, scale: 0.55 } : false}
          animate={{ rotate: 0, opacity: 1, scale: 1 }}
          variants={{ hover: { rotate: -7, scale: 1.055 } }}
          transition={animated ? { ...spring, stiffness: 136, damping: 16 } : { duration: 0 }}
        >
          {[0.42, 0.57].map((delay) => (
            <motion.span
              key={delay}
              className="brand-star"
              initial={animated ? { scale: 0.2, rotate: -70 } : false}
              animate={{ scale: 1, rotate: 0 }}
              variants={{ hover: { rotate: 90, scale: 1.4 } }}
              transition={
                animated ? { ...spring, damping: 16, delay: arriving ? delay : 0 } : { duration: 0 }
              }
            />
          ))}
        </motion.span>
        <motion.img
          src={logo}
          alt=""
          draggable={false}
          initial={animated ? { rotate: -28, scale: 0.35, opacity: 0 } : false}
          animate={{ rotate: 0, scale: 1, opacity: 1 }}
          variants={{ hover: { rotate: 8, scale: 1.06, transition: { ...spring, damping: 21 } } }}
          transition={animated ? { ...spring, damping: 21, delay: arriving ? 0.3 : 0 } : { duration: 0 }}
          onAnimationComplete={() => setArriving(false)}
        />
      </span>
      <span className="brand-word">
        App<span>Zero</span>
      </span>
    </motion.div>
  )
}
