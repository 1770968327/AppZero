import { motion } from 'motion/react'
import { useReducedMotion } from '../src/lib/media'
import mark from '../src/assets/appzero.svg'

type Props = { phase: 'options' | 'working' | 'done'; removing: boolean; progress: number }

const orbit = 'M22 195 C39 267 312 145 300 91'
const settle = { type: 'spring', damping: 19, stiffness: 204, mass: 0.85 } as const

export function Artwork({ phase, removing, progress }: Props) {
  const reduced = useReducedMotion()
  const settled = phase === 'done'
  const active = phase === 'working'
  const elevation = settled ? 3 : active ? 12 : -2
  return (
    <svg viewBox="0 0 324 315" className="illustration" aria-hidden="true">
      <defs>
        <linearGradient id="slab" x1="0" y1="0" x2="1" y2="0">
          <stop stopColor="#6985ff" />
          <stop offset=".36" stopColor="#455af4" />
          <stop offset=".53" stopColor="#748fff" />
          <stop offset=".72" stopColor="#4b4bdb" />
          <stop offset="1" stopColor="#7d71ff" />
        </linearGradient>
        <linearGradient id="rim" x1="0" y1="0" x2="1" y2="1">
          <stop stopColor="#fff" />
          <stop offset=".42" stopColor="#86dfff" />
          <stop offset=".65" stopColor="#fafaff" />
          <stop offset="1" stopColor="#a997ff" />
        </linearGradient>
        <linearGradient id="glass" x1=".07" y1=".25" x2=".85" y2=".8">
          <stop stopColor="#c6f4ff" />
          <stop offset=".45" stopColor="#7db6ff" />
          <stop offset="1" stopColor="#a096ff" />
        </linearGradient>
        <linearGradient id="tileTop" x1=".42" y1="0" x2=".65" y2="1">
          <stop stopColor="white" />
          <stop offset=".6" stopColor="#fcfdff" />
          <stop offset="1" stopColor="#dbe8ff" />
        </linearGradient>
        <linearGradient id="side" x1="0" y1="0" x2=".95" y2="1">
          <stop stopColor="#e6fbff" />
          <stop offset=".38" stopColor="#9ed4ff" />
          <stop offset=".62" stopColor="#718ff1" />
          <stop offset=".75" stopColor="#e4f3ff" />
          <stop offset="1" stopColor="#9483ff" />
        </linearGradient>
        <linearGradient id="light" x1="0" y1="1" x2="0" y2="0">
          <stop stopColor="white" stopOpacity=".82" />
          <stop offset=".94" stopColor="#fff" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="comet" gradientUnits="userSpaceOnUse" x1="22" y1="195" x2="300" y2="91">
          <stop stopColor="#25c8ed" />
          <stop offset=".27" stopColor="#459aff" />
          <stop offset=".55" stopColor="#786eff" />
          <stop offset=".8" stopColor="#47afff" />
          <stop offset="1" stopColor="#40e2ed" />
        </linearGradient>
        <radialGradient id="pool">
          <stop stopColor="#4562ff" stopOpacity=".58" />
          <stop offset=".6" stopColor="#6175ff" stopOpacity=".28" />
          <stop offset="1" stopColor="#907dff" stopOpacity="0" />
        </radialGradient>
        <filter x="-60%" y="-70%" width="220%" height="240%" id="blur">
          <feGaussianBlur stdDeviation="8" />
        </filter>
        <path
          id="plate"
          d="M67 207 Q56 201 67 195 L148 155 Q162 149 176 155 L257 195 Q268 201 257 207 L176 247 Q162 254 148 247Z"
        />
        <path
          id="base"
          d="M61.5 201 Q62 204 67 206 L148 246 Q162 252 176 246 L257 206 Q262 204 262.5 201 V212 Q262 215 257 218 L176 258 Q162 265 148 258 L67 218 Q62 215 61.5 212Z"
        />
        <path id="star" d="M0 -10 Q1.6 -1.5 9 0 Q1.6 1.7 0 10 Q-1.6 1.5 -9 0 Q-1.6 -1.5 0 -10Z" />
      </defs>
      <ellipse cx="162" cy="247" rx="137" ry="48" fill="url(#pool)" />
      <g fill="none" stroke="currentColor" strokeWidth="1" strokeLinecap="round">
        <path
          d="M35 224 Q20 217 35 210L149 153Q162 146 175 153L289 210Q304 217 289 224L175 281Q162 288 149 281Z"
          strokeDasharray="3 6"
          opacity=".54"
        />
        <path d="M300 91 C288 41 3 118 22 195" stroke="url(#comet)" opacity=".5" />
      </g>
      <use href="#base" fill="url(#slab)" stroke="#6b76f8" strokeWidth=".7" />
      <use href="#plate" fill="url(#glass)" stroke="url(#rim)" strokeWidth="2" />
      <motion.g initial={reduced ? false : { y: -3 }} animate={{ y: active ? -7 : -16 }} transition={settle}>
        <use href="#base" fill="url(#rim)" opacity=".86" stroke="white" />
        <use href="#plate" fill="url(#glass)" stroke="white" strokeWidth="1.6" />
        <use
          href="#plate"
          fill="url(#tileTop)"
          transform="translate(20.25 25.125) scale(.875)"
          opacity=".9"
        />
      </motion.g>
      <path fill="url(#light)" d="M78 183V67H246V183L162 224Z" />
      <motion.ellipse
        cx="161"
        cy="191"
        rx="56"
        ry="13"
        fill="#576be5"
        filter="url(#blur)"
        animate={{ opacity: active ? 0.5 : 0.34, scaleX: active ? 1 : 0.85 }}
        transition={reduced ? { duration: 0 } : settle}
      />
      <motion.g
        initial={reduced ? false : { opacity: 0.45, y: -22, rotate: -15 }}
        animate={{ opacity: 1, y: elevation, rotate: active ? -3 : -10 }}
        transition={settle}
        style={{ transformOrigin: '161px 119px' }}
      >
        <g transform="translate(161 119) skewX(-3) translate(-161 -119)">
          <rect
            x="95"
            y="53"
            width="139"
            height="139"
            rx="36"
            fill="#4d64ec"
            opacity=".21"
            filter="url(#blur)"
          />
          <rect x="96" y="51" width="139" height="139" rx="35" fill="url(#side)" stroke="#e0f4ff" />
          <rect
            x="88"
            y="45"
            width="139"
            height="139"
            rx="35"
            fill="url(#tileTop)"
            stroke="#fff"
            strokeWidth="2.5"
          />
          <rect
            x="92"
            y="49"
            width="131"
            height="131"
            rx="32"
            fill="none"
            stroke="white"
            strokeOpacity=".52"
          />
          <image href={mark} x="112" y="70" width="93" height="93" />
        </g>
      </motion.g>
      <g fill="none" strokeLinecap="round">
        <path d={orbit} stroke="url(#comet)" opacity=".33" strokeWidth="1.5" />
        <motion.path
          d={orbit}
          stroke="url(#comet)"
          strokeWidth="2.5"
          opacity={active ? 1 : 0.52}
          initial={reduced ? false : { pathLength: 0 }}
          animate={{ pathLength: active ? progress : settled ? 1 : 0.16 }}
          transition={{ duration: reduced ? 0 : 0.3, ease: 'easeOut' }}
        />
      </g>
      <g>
        {[
          [50, 72, 1, '#6a73ff'],
          [261, 52, 1.3, '#31c7ee'],
          [274, 134, 0.7, '#9482ff'],
          [55, 156, 0.6, '#2dd0e6'],
          [244, 253, 0.55, '#8c83ff'],
        ].map(([x, y, scale, color], i) => (
          <g key={i} transform={'translate(' + x + ' ' + y + ') scale(' + scale + ')'}>
            <use
              href="#star"
              className="spark"
              fill={String(color)}
              style={{ animationDelay: i * 65 + 'ms' }}
            />
          </g>
        ))}
        <circle cx="72" cy="46" r="2.7" fill="#7ca8ff" />
        <circle cx="287" cy="190" r="3" fill="#8387ff" />
        <circle cx="43" cy="203" r="2.5" fill="#56bfed" />
      </g>
      {settled && !removing && !reduced && (
        <g transform="translate(162 125)">
          {Array.from({ length: 14 }, (_, i) => (
            <g key={i} transform={'rotate(' + i * (360 / 14) + ')'}>
              <circle
                className="mote"
                r={i % 2 ? 2.4 : 3}
                fill={['#39dce6', '#7f77ff', '#3b95ff'][i % 3]}
                style={{ animationDelay: (i % 3) * 46 + 'ms' }}
              />
            </g>
          ))}
        </g>
      )}
    </svg>
  )
}
