import { motion, useMotionValue, useSpring, useTransform } from 'motion/react'
import { useEffect, useId, useSyncExternalStore } from 'react'
import { useMotionEnabled } from '@/lib/appearance'
import { spring } from './common'
const visible = () => !document.hidden
const subscribe = (notify: () => void) => {
  document.addEventListener('visibilitychange', notify)
  return () => document.removeEventListener('visibilitychange', notify)
}
function useAmbient() {
  const shown = useSyncExternalStore(subscribe, visible)
  return useMotionEnabled() && shown
}
export function DropArt({ active = false }: { active?: boolean }) {
  const u = useId().replaceAll(':', ''),
    url = (s: string) => 'url(#' + u + s + ')'
  const off = !useAmbient()
  return (
    <motion.svg
      aria-hidden
      className="drop-art"
      viewBox="0 0 164 97"
      fill="none"
      initial={false}
      animate={active && !off ? 'up' : 'idle'}
      whileHover={off ? undefined : 'up'}
      variants={{ idle: { scale: 1 }, up: { scale: 1.055 } }}
      transition={off ? { duration: 0 } : spring}
    >
      <defs>
        <linearGradient id={u + 'base'} x1="36" x2="128" y1="39" y2="80" gradientUnits="userSpaceOnUse">
          <stop stopColor="#61DCFC" />
          <stop offset=".48" stopColor="#4882FB" />
          <stop offset="1" stopColor="#7355F6" />
        </linearGradient>
        <linearGradient id={u + 'top'} x1="75" x2="100" y1="17" y2="81" gradientUnits="userSpaceOnUse">
          <stop stopColor="#C0FDFF" />
          <stop offset=".48" stopColor="#97BFFF" />
          <stop offset="1" stopColor="#8885FF" />
        </linearGradient>
        <linearGradient id={u + 'paper'} x1="0" y1="0" x2="0.8" y2="1">
          <stop stopColor="white" />
          <stop offset=".45" stopColor="#E9F6FF" />
          <stop offset="1" stopColor="#B4CCFF" />
        </linearGradient>
        <linearGradient id={u + 'arrow'} x1="0" x2=".55" y2="1">
          <stop stopColor="#27BBF7" />
          <stop offset="1" stopColor="#5253EC" />
        </linearGradient>
        <filter id={u + 'blur'} x="-60%" y="-100%" width="220%" height="320%">
          <feGaussianBlur stdDeviation="5" />
        </filter>
      </defs>
      <ellipse cx="84" cy="81" rx="40" ry="6.5" fill="#4451E3" opacity=".32" filter={url('blur')} />
      <path
        d="m27 66 51 24q5 2 10 0l49-25q5-2 0-5L86 37q-4-2-9 0L27 61q-5 2.5 0 5Z"
        stroke="#7499FC"
        opacity=".48"
        strokeDasharray="3 4"
      />
      <path d="M39 55v6q0 3 4 5l35 16q5 2 10 0l34-17q4-2 4-5v-7Z" fill={url('base')} />
      <path
        d="m42 58 36 17q5 2 10 0l35-18q6-3 0-6L86 35q-5-2-10 0L42 52q-6 3 0 6Z"
        fill={url('top')}
        stroke="#F0FCFF"
        strokeWidth="1.3"
      />
      <path
        d="m61 58 17 8q4 2 8 0l17-8"
        stroke="#534BED"
        strokeWidth="5"
        strokeLinecap="round"
        opacity=".65"
      />
      <motion.g variants={{ up: { y: -7, rotate: 4 }, idle: { y: 0, rotate: 0 } }} transition={spring}>
        <path d="m63 21 36-8q5-1 7 4l6 31-32 15-15-7-6-29q-1-5 4-6Z" fill="#5E6BFF" />
        <path
          d="M65 17h31q5 0 5 6v32l-18 9-23-10V23q0-6 5-6Z"
          fill="white"
          opacity=".6"
          transform="rotate(9 81 41)"
        />
        <path
          d="m60 8 26 3q2 0 4 2l8 11q1 1 1 4l-3 29-14 6-26-11 3-40q0-4 5-4Z"
          fill={url('paper')}
          stroke="white"
          strokeWidth="1.5"
        />
        <path d="m87 12-1 8q0 4 4 5l9 1" fill="#9EB9FF" />
        <motion.path
          d="M78 26 76 44m-7-10 7 10 10-7"
          stroke={url('arrow')}
          strokeWidth="5.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          variants={{ idle: { y: 0 }, up: { y: [0, 4, 0] } }}
          transition={off ? { duration: 0 } : { duration: 0.52, ease: 'easeInOut' }}
        />
      </motion.g>
      <path
        d="M43 49 78 65q5 2 10 0l35-18 1 8q0 2-3 4L88 76q-5 2-10 0L44 60q-3-1-3-5Z"
        fill={url('base')}
        opacity=".66"
        stroke="white"
        strokeWidth="1.25"
      />
      {[
        [38, 26, 5],
        [119, 19, 6],
        [133, 37, 2.8],
        [22, 43, 2.6],
      ].map(([x, y, r], i) => (
        <g transform={`translate(${x},${y}) scale(${r / 5})`} key={i}>
          <motion.path
            d="M0 -6Q.4-.5 6 0Q.4.5 0 6Q-.4.5-6 0Q-.4-.5 0-6"
            fill={i % 2 ? '#28C7D9' : '#7579FF'}
            variants={{
              idle: { scale: 1, opacity: 0.87 },
              up: { scale: [1, 1.4, 1], opacity: [0.87, 1, 0.87] },
            }}
            transition={off ? { duration: 0 } : { duration: 0.54, delay: i * 0.065 }}
          />
        </g>
      ))}
    </motion.svg>
  )
}

export function OrbitArt({
  type = 'scan',
  live = false,
}: {
  type?: 'scan' | 'track' | 'mod' | 'vault'
  live?: boolean
}) {
  const disabled = !useAmbient()
  const px = useMotionValue(0),
    py = useMotionValue(0)
  const x = useSpring(px, { stiffness: 120, damping: 16 }),
    y = useSpring(py, { stiffness: 120, damping: 16 })
  const rot = useTransform(x, [-20, 20], [-10, 10])
  useEffect(() => {
    if (disabled) {
      px.jump(0)
      py.jump(0)
      x.jump(0)
      y.jump(0)
    }
  }, [disabled, px, py, x, y])
  return (
    <div
      className={'orb-art ' + type}
      aria-hidden
      onPointerMove={(e) => {
        if (disabled) return
        const b = e.currentTarget.getBoundingClientRect()
        px.set((e.clientX - b.left - b.width / 2) * 0.13)
        py.set((e.clientY - b.top - b.height / 2) * 0.13)
      }}
      onPointerLeave={() => {
        px.set(0)
        py.set(0)
      }}
    >
      <motion.div className="orb-frame" style={{ x, y, rotate: rot }}>
        <div className="orb-shadow" />
        {[0, 1, 2].map((n) => (
          <motion.div
            key={n}
            className={`orbit-tile t${n}`}
            animate={disabled ? { y: 0 } : { y: [0, -(4 + n * 2), 0] }}
            transition={
              disabled
                ? { duration: 0 }
                : {
                    duration: live ? 1.6 : 2.1,
                    repeat: live ? Infinity : 0,
                    delay: n * 0.13,
                    ease: 'easeInOut',
                  }
            }
          >
            <div />
          </motion.div>
        ))}
        <motion.svg
          viewBox="0 0 128 128"
          className="orb-rings"
          animate={disabled ? { rotate: 0 } : { rotate: live ? 360 : 42 }}
          transition={
            disabled
              ? { duration: 0 }
              : { repeat: live ? Infinity : 0, duration: live ? 5 : 2.4, ease: live ? 'linear' : 'easeOut' }
          }
        >
          <circle cx="64" cy="64" r="61" stroke="currentColor" strokeDasharray="1.8 5.5" fill="none" />
          <circle cx="64" cy="3" r="3" fill="currentColor" />
          <circle cx="64" cy="125" r="2.5" fill="currentColor" />
        </motion.svg>
        <svg
          viewBox="0 0 75 70"
          className="orb-icon"
          stroke="white"
          strokeWidth="4.5"
          fill="none"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          {type === 'scan' ? (
            <>
              <circle cx="34" cy="26" r="14" />
              <path d="m45 37 10 10" />
            </>
          ) : type === 'mod' ? (
            <>
              <path d="m30 12-10 4-5 22q0 7 6 5l9-8h15l9 8q6 2 6-5l-5-22-10-4h-15ZM24 25h10m-5-5v10m14-6h.2m6-4h.2" />
            </>
          ) : type === 'vault' ? (
            <path d="m37 8 18 7v13q-1 13-18 20-17-7-18-20V15L37 8Zm-8 18 6 6 11-12" />
          ) : (
            <path d="M14 26h9l6-13 9 28 8-23 6 8h9" />
          )}
        </svg>
      </motion.div>
    </div>
  )
}
