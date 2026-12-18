import { type ReactNode, Suspense, lazy } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useVideoSearch } from '@/lib/videoSearch'
import { useAZ } from '@/lib/state'
import { spring } from './common'
import './VideoSearch.css'

// The video page preloads these controls. Keep them out of the initial shell,
// while still allowing the dialog to open from any other page.
const SearchCard = lazy(() => import('./VideoSearch').then((m) => ({ default: m.SearchCard })))
const SearchDialog = lazy(() => import('./VideoSearch').then((m) => ({ default: m.SearchDialog })))

export function SearchSlot({ children }: { children: ReactNode }) {
  const task = useVideoSearch((s) => s.task)
  const active = useVideoSearch((s) => s.active)
  const open = useVideoSearch((s) => s.open)
  const scanning = task && task.state !== 'failed'
  const reduced = useReducedMotion()
  const motionOn = useAZ((s) => s.settings.motion) && !reduced
  return (
    <div className="vs-slot">
      <AnimatePresence mode="wait" initial={false}>
        <motion.div
          key={scanning ? 'scan' : 'drop'}
          className="vs-slot-inner"
          initial={{ opacity: 0, y: motionOn ? 8 : 0, scale: motionOn ? 0.96 : 1 }}
          animate={
            scanning && open && motionOn
              ? { opacity: 0.7, y: 7, scale: 0.94 }
              : { opacity: 1, y: 0, scale: 1 }
          }
          exit={{
            opacity: 0,
            y: motionOn ? -5 : 0,
            scale: motionOn ? 0.98 : 1,
            transition: { duration: motionOn ? 0.11 : 0 },
          }}
          transition={
            motionOn
              ? { ...spring, stiffness: 385, damping: 29, opacity: { duration: 0.16 } }
              : { duration: 0 }
          }
        >
          {scanning ? (
            <Suspense fallback={null}>
              <SearchCard task={task} active={active} />
            </Suspense>
          ) : (
            children
          )}
        </motion.div>
      </AnimatePresence>
      {task && open && active && (
        <Suspense fallback={null}>
          <SearchDialog />
        </Suspense>
      )}
    </div>
  )
}
