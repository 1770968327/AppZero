import type { ReactNode } from 'react'
import { deferredView } from '@/lib/deferredView'
import { motion } from 'motion/react'
import { useVideoSearch } from '@/lib/videoSearch'
import { useMotionEnabled } from '@/lib/appearance'
import { spring } from './common'
import './VideoSearch.css'

// The video page preloads these controls. Keep them out of the initial shell,
// while still allowing the dialog to open from any other page.
const SearchCard = deferredView(
  async () => (await import('./VideoSearch')).SearchCard,
  <div className="vs-pending" />,
)
const SearchDialog = deferredView(async () => (await import('./VideoSearch')).SearchDialog)

export function SearchSlot({ children }: { children: ReactNode }) {
  const state = useVideoSearch((s) => s.task?.state)
  const active = useVideoSearch((s) => s.active)
  const open = useVideoSearch((s) => s.open)
  const stage = active ? (open ? 'dialog' : 'card') : state && state !== 'failed' ? 'done' : 'drop'
  const motionOn = useMotionEnabled()
  return (
    <div className="vs-slot">
      <div className="vs-slot-inner" data-stage={stage} data-state={state}>
        {/* Keep a single surface across transitions. Only its shape is projected,
            so labels stay sharp and a departing button can never receive a click. */}
        <motion.div
          aria-hidden="true"
          className="vs-hull"
          initial={false}
          layout={motionOn}
          layoutDependency={stage}
          animate={{ opacity: stage === 'drop' ? 0 : 1, borderRadius: stage === 'dialog' ? 25 : 15 }}
          transition={
            motionOn
              ? { ...spring, stiffness: 410, damping: 30, opacity: { duration: 0.16 } }
              : { duration: 0 }
          }
        />
        {stage === 'drop' ? children : <SearchCard />}
      </div>
      {state && open && active && <SearchDialog />}
    </div>
  )
}
