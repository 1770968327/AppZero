import { motion } from 'motion/react'
import type { ReactNode } from 'react'
import { go, useAZ } from '@/lib/state'
import { useMotionEnabled } from '@/lib/appearance'
import type { Page } from '@/lib/types'
import { Header } from './common'

// Keep the existing page identifiers for shortcuts, launch intents and deep links.
export const sections = {
  library: {
    title: '软件管理',
    pages: [
      ['library', '软件列表'],
      ['monitor', '安装跟踪'],
    ],
  },
  vault: {
    title: '恢复与记录',
    pages: [
      ['vault', '恢复中心'],
      ['history', '操作时间线'],
    ],
  },
} as const

type SectionPage = (typeof sections)[keyof typeof sections]['pages'][number][0]

export function navPage(page: SectionPage): keyof typeof sections
export function navPage(page: Page): Page
export function navPage(page: Page) {
  if (page === 'monitor') return 'library'
  if (page === 'history') return 'vault'
  return page
}

export function SectionHeader({
  page,
  subtitle,
  actions,
}: {
  page: SectionPage
  subtitle: ReactNode
  actions: ReactNode
}) {
  const watching = useAZ((s) => !!s.activeTrace)
  const animated = useMotionEnabled()
  const parent = navPage(page)
  const { title, pages } = sections[parent]
  return (
    <div className="section-header">
      <Header title={title} actions={actions} />
      <div className="section-strip">
        <div className="section-tabs" role="group" aria-label={title + '分页'}>
          <div className="tab-list">
            {pages.map(([id, label]) => (
              <button
                type="button"
                key={id}
                aria-pressed={id === page}
                onClick={(event) => {
                  if (page === id) return
                  go(id)
                  if (event.detail === 0) {
                    requestAnimationFrame(() =>
                      document
                        .querySelector<HTMLElement>('.page:not([inert]) .section-tabs [aria-pressed="true"]')
                        ?.focus({ preventScroll: true }),
                    )
                  }
                }}
              >
                {label}
                {id === 'monitor' && watching && <span className="live-dot" aria-hidden="true" />}
                {page === id && (
                  <motion.i
                    layoutId={animated ? 'section-' + parent : undefined}
                    transition={{ layout: { type: 'spring', stiffness: 565, damping: 35, mass: 0.7 } }}
                    aria-hidden="true"
                  />
                )}
              </button>
            ))}
          </div>
        </div>
        <div className="subtitle">{subtitle}</div>
      </div>
    </div>
  )
}
