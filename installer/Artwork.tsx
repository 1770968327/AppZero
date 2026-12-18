import { motion, useReducedMotion } from 'motion/react'
import mark from '../src/assets/appzero.svg'

type Props = { phase: 'options' | 'working' | 'done'; removing: boolean }

export function Artwork({ phase, removing }: Props) {
  const reduced = useReducedMotion()
  const settled = phase === 'done'
  const active = phase === 'working'
  const float = settled ? 8 : active ? 15 : 0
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
        <path d="M42 148V182M53 111V169M276 83V163M286 143V174" strokeDasharray="2 5" opacity=".5" />
      </g>
      <use href="#base" fill="url(#slab)" stroke="#6b76f8" strokeWidth=".7" />
      <use href="#plate" fill="url(#glass)" stroke="url(#rim)" strokeWidth="2" />
      <g transform="translate(0,-10)">
        <use href="#base" fill="url(#rim)" opacity=".86" stroke="white" />
        <use href="#plate" fill="url(#glass)" stroke="white" strokeWidth="1.6" />
        <use
          href="#plate"
          fill="url(#tileTop)"
          transform="translate(20.25 25.125) scale(.875)"
          opacity=".9"
        />
      </g>
      <path fill="url(#light)" d="M78 191V67H246V191L162 232Z" />
      <motion.ellipse
        cx="161"
        cy="196"
        rx="56"
        ry="13"
        fill="#576be5"
        filter="url(#blur)"
        animate={{ opacity: settled ? 0.55 : 0.32, scaleX: settled ? 1 : 0.85 }}
      />
      <motion.g
        initial={reduced ? false : { opacity: 0, y: -12 }}
        animate={{ opacity: 1, y: float }}
        transition={{ type: 'spring', damping: 19, stiffness: 140 }}
      >
        <motion.g
          animate={reduced || settled ? { y: 0 } : { y: [0, -6, 0] }}
          transition={{ duration: active ? 1.7 : 4.2, repeat: settled ? 0 : Infinity, ease: 'easeInOut' }}
        >
          <g transform="translate(161 119) rotate(-10) skewX(-3) translate(-161 -119)">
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
      </motion.g>
      <g>
        {[
          [50, 72, 1, '#6a73ff'],
          [261, 52, 1.3, '#31c7ee'],
          [275, 122, 0.7, '#9482ff'],
          [65, 156, 0.6, '#2dd0e6'],
          [244, 253, 0.55, '#8c83ff'],
        ].map(([x, y, scale, color], i) => (
          <g key={i} transform={'translate(' + x + ' ' + y + ') scale(' + scale + ')'}>
            <motion.use
              href="#star"
              fill={String(color)}
              animate={
                !reduced && !settled
                  ? { opacity: [0.55, 1, 0.55], scale: [0.83, 1.07, 0.83] }
                  : { opacity: 1, scale: 1 }
              }
              transition={{ duration: 2.6, delay: i * 0.43, repeat: Infinity }}
            />
          </g>
        ))}
        <circle cx="72" cy="46" r="2.7" fill="#7ca8ff" />
        <circle cx="287" cy="190" r="3" fill="#8387ff" />
        <circle cx="43" cy="203" r="2.5" fill="#56bfed" />
      </g>
      {settled && (
        <motion.g
          initial={reduced ? false : { scale: 0 }}
          animate={{ scale: 1 }}
          transition={{ type: 'spring', damping: 14, delay: 0.06 }}
          style={{ transformOrigin: '216px 175px' }}
        >
          <circle
            cx="216"
            cy="175"
            r="23"
            stroke="white"
            strokeWidth="4"
            fill={removing ? '#615beb' : '#12af88'}
          />
          <motion.path
            d="M205 175l7 7 15-16"
            stroke="white"
            fill="none"
            strokeWidth="4"
            strokeLinecap="round"
            strokeLinejoin="round"
            initial={{ pathLength: reduced ? 1 : 0 }}
            animate={{ pathLength: 1 }}
            transition={{ duration: 0.28, delay: 0.25 }}
          />
        </motion.g>
      )}
    </svg>
  )
}
