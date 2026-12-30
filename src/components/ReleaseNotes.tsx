import { useRef, useState, type KeyboardEvent } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { Popover } from 'radix-ui'
import { ChevronDown, Moon, Sun, X } from 'lucide-react'
import { toggleTheme, useMotionEnabled } from '@/lib/appearance'
import history from '@/release-notes.json'
import { easing, logo, spring } from './common'
import './ReleaseNotes.css'

const seenKey = 'appzero:release-notes:seen'

function hasRead(version: string) {
  try {
    return localStorage.getItem(seenKey) === version
  } catch {
    return false
  }
}

function releaseDate(date: string, through?: string) {
  const start = date.replaceAll('-', '.')
  if (!through) return start
  return (
    start + '–' + (through.slice(0, 7) === date.slice(0, 7) ? through.slice(8) : through.replaceAll('-', '.'))
  )
}

function navigateHistory(event: KeyboardEvent<HTMLDivElement>) {
  if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
  const rows = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('.release-row'))
  const index = rows.indexOf(event.target as HTMLButtonElement)
  if (index < 0) return
  const next = {
    ArrowUp: Math.max(0, index - 1),
    ArrowDown: Math.min(rows.length - 1, index + 1),
    Home: 0,
    End: rows.length - 1,
  }[event.key]
  if (next === undefined) return
  event.preventDefault()
  rows[next].focus({ preventScroll: true })
  rows[next].scrollIntoView({ block: 'nearest' })
}

export default function ReleaseNotes({ version, dark }: { version: string; dark: boolean }) {
  const [open, setOpen] = useState(false)
  const [unread, setUnread] = useState(() => !hasRead(version))
  const [expanded, setExpanded] = useState<string | null>(version)
  const first = useRef<HTMLButtonElement>(null)
  const animate = useMotionEnabled()

  function changeOpen(show: boolean) {
    if (show) setExpanded(version)
    setOpen(show)
  }

  return (
    <Popover.Root open={open} onOpenChange={changeOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          className="version"
          data-unread={unread || undefined}
          aria-label={`查看更新日志，v${version}${unread ? '，有新内容' : ''}`}
          title="查看更新日志"
        >
          v{version}
        </button>
      </Popover.Trigger>
      <Popover.Portal forceMount>
        <AnimatePresence>
          {open && (
            <Popover.Content
              forceMount
              asChild
              side="top"
              align="start"
              alignOffset={-145}
              collisionPadding={12}
              sideOffset={6}
              aria-labelledby="release-notes-title"
              onOpenAutoFocus={(event) => {
                event.preventDefault()
                first.current?.focus({ preventScroll: true })
                setUnread(false)
                try {
                  localStorage.setItem(seenKey, version)
                } catch {
                  // Keep the read state for this session if local storage is unavailable.
                }
              }}
            >
              <motion.div
                className="release-log"
                initial={animate ? { opacity: 0, y: 7, scale: 0.98 } : false}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{
                  opacity: 0,
                  y: animate ? 5 : 0,
                  scale: animate ? 0.985 : 1,
                  transition: { duration: animate ? 0.12 : 0 },
                }}
                transition={
                  animate ? { ...spring, damping: 29, opacity: { duration: 0.15 } } : { duration: 0 }
                }
              >
                <div className="release-head">
                  <img src={logo} alt="" draggable={false} />
                  <h2 id="release-notes-title">更新日志</h2>
                  <div className="release-sky" aria-hidden="true">
                    <i />
                    <i />
                  </div>
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={dark ? '切换为浅色主题' : '切换为深色主题'}
                    onClick={(event) => toggleTheme(event.currentTarget)}
                  >
                    {dark ? <Sun size={18} /> : <Moon size={18} />}
                  </button>
                  <Popover.Close asChild>
                    <button type="button" className="icon-btn" aria-label="关闭更新日志">
                      <X size={18} />
                    </button>
                  </Popover.Close>
                </div>
                <div className="release-history" onKeyDown={navigateHistory}>
                  {history.map(({ version: id, date, through, summary, items }) => {
                    const active = expanded === id
                    const current = id === version
                    const panel = 'release-' + id
                    return (
                      <article key={id} className="release-entry">
                        <button
                          type="button"
                          className="release-row"
                          ref={current ? first : undefined}
                          aria-expanded={active}
                          aria-controls={panel}
                          onClick={() => setExpanded(active ? null : id)}
                        >
                          <span className="release-line">
                            <strong>v{id}</strong>
                            {current && <span className="release-current">当前版本</span>}
                            <time dateTime={date}>{releaseDate(date, through)}</time>
                            <ChevronDown size={16} />
                          </span>
                          <span className="release-summary">{summary}</span>
                        </button>
                        <motion.div
                          id={panel}
                          initial={false}
                          aria-hidden={!active}
                          className="release-fold"
                          animate={{ height: active ? 'auto' : 0, opacity: active ? 1 : 0 }}
                          transition={{ duration: animate ? 0.22 : 0, ease: easing }}
                          onAnimationComplete={() => {
                            if (!active) return
                            const node = document.getElementById(panel)?.parentElement
                            if (node?.parentElement && node.querySelector('[aria-expanded=true]:focus'))
                              node.scrollIntoView({
                                block:
                                  node.offsetHeight > node.parentElement.clientHeight ? 'start' : 'nearest',
                                behavior: animate ? 'smooth' : 'instant',
                              })
                          }}
                        >
                          <ul>
                            {items.map(([kind, text]) => (
                              <li key={kind + text}>
                                <span data-kind={kind}>{kind}</span>
                                {text}
                              </li>
                            ))}
                          </ul>
                        </motion.div>
                      </article>
                    )
                  })}
                </div>
                <Popover.Arrow className="release-arrow" width={20} height={10} />
              </motion.div>
            </Popover.Content>
          )}
        </AnimatePresence>
      </Popover.Portal>
    </Popover.Root>
  )
}
