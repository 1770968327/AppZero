import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { motion } from 'motion/react'
import { Check, Type } from 'lucide-react'
import { Button, Input, Modal, SearchField, Empty, spring } from './common'
import { useMotionEnabled } from '@/lib/appearance'
import { matches } from '@/lib/utils'
import type { Typeface } from '@/lib/types'

// Nothing in this picker changes the active UI until the user applies a choice.
// Render the samples in their local families, keeping the controls legible even
// when browsing handwriting and decorative display fonts.
export function FontBrowser({
  fonts,
  latin,
  current,
  apply,
  close,
}: {
  fonts: Typeface[]
  latin: boolean
  current: string
  apply: (choice: Typeface) => void
  close: () => void
}) {
  const [query, search] = useState('')
  const [sample, write] = useState('')
  const animate = useMotionEnabled()
  const currentIndex = () =>
    Math.max(
      0,
      fonts.findIndex((f) => f.name === current),
    )
  const [index, move] = useState(currentIndex)
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const filtered = query.trim() ? fonts.filter((f) => matches(query, f.name, f.full)) : fonts
  const focus = filtered[index]
  const label = latin ? '英文与数字' : '中文字体'
  const line = sample.trim() || (latin ? 'AppZero · Aa 0123' : '轻卸 · 软件管理与恢复')
  useEffect(() => {
    const id = requestAnimationFrame(() => field.current?.focus({ preventScroll: true }))
    return () => cancelAnimationFrame(id)
  }, [])
  useLayoutEffect(() => {
    if (focus) list.current?.children[index]?.scrollIntoView({ block: 'nearest' })
  }, [index, focus, query])
  function keys(e: KeyboardEvent) {
    if (e.nativeEvent.isComposing || e.altKey || e.metaKey) return
    if (e.ctrlKey && ['f', 'k'].includes(e.key.toLowerCase())) {
      e.preventDefault()
      field.current?.focus()
      field.current?.select()
      return
    }
    if (e.target instanceof HTMLButtonElement) return
    if (e.ctrlKey || !filtered.length) return
    const inside = e.target === list.current
    if (e.key === 'Enter') {
      e.preventDefault()
      if (focus) apply(focus)
      return
    }
    const end = filtered.length - 1
    const step = Math.max(
      1,
      Math.floor((list.current?.clientHeight || 0) / (list.current?.children[0]?.clientHeight || 60)),
    )
    const next =
      e.key === 'ArrowDown'
        ? index + 1
        : e.key === 'ArrowUp'
          ? index - 1
          : e.key === 'PageDown'
            ? index + step
            : e.key === 'PageUp'
              ? index - step
              : inside && e.key === 'Home'
                ? 0
                : inside && e.key === 'End'
                  ? end
                  : null
    if (next !== null) {
      e.preventDefault()
      move(Math.max(0, Math.min(end, next)))
      if (!inside) list.current?.focus({ preventScroll: true })
    }
  }
  return (
    <Modal
      className="font-browser"
      title={
        <>
          <Type size={20} className="brand-text" />
          {label}
          <small className="muted num" aria-live="polite">
            {filtered.length} 款
          </small>
        </>
      }
      close={close}
      footer={
        <>
          <div className="min-w-0 flex-1">
            <p className="text-xs muted ellipsis">{focus ? '所选字体' : '未选择字体'}</p>
            <strong title={focus?.name} className="block ellipsis">
              {focus?.name || '—'}
            </strong>
          </div>
          <Button variant="ghost" onClick={close}>
            取消
          </Button>
          <Button disabled={!focus} onClick={() => focus && apply(focus)}>
            使用此字体
          </Button>
        </>
      }
    >
      <div className="font-filter" onKeyDown={keys}>
        <SearchField
          inputRef={field}
          value={query}
          onChange={(v) => {
            search(v)
            move(v.trim() ? 0 : currentIndex())
          }}
          placeholder="搜索字体名称"
        />
        <Input
          aria-label="替换试样"
          value={sample}
          onChange={(e) => write(e.target.value)}
          maxLength={68}
          placeholder="输入试写文字"
        />
      </div>
      {filtered.length ? (
        <div
          role="listbox"
          className="sample-list"
          tabIndex={0}
          ref={list}
          aria-activedescendant={'azfont-' + index}
          aria-label={label}
          aria-keyshortcuts="Control+f Control+k"
          onKeyDown={keys}
        >
          {filtered.map((f, n) => (
            <div
              key={f.name}
              id={'azfont-' + n}
              role="option"
              aria-label={f.name}
              aria-current={f.name === current || undefined}
              aria-selected={index === n}
              title={f.full || f.name}
              onClick={() => {
                move(n)
                list.current?.focus({ preventScroll: true })
              }}
              onDoubleClick={() => apply(f)}
            >
              <div className="min-w-0">
                <span className="block ellipsis">{f.name}</span>
                {f.name === current && <small className="brand-text">当前使用</small>}
              </div>
              <span
                aria-hidden
                className="font-sample ellipsis"
                style={{ fontFamily: JSON.stringify(f.name) + ', var(--ui)' }}
              >
                {line}
              </span>
              {index === n && (
                <motion.span
                  className="font-mark"
                  initial={animate ? { scale: 0.75, opacity: 0 } : false}
                  animate={{ scale: 1, opacity: 1 }}
                  transition={animate ? { ...spring, damping: 20 } : { duration: 0 }}
                >
                  <Check size={14} strokeWidth={2.5} />
                </motion.span>
              )}
            </div>
          ))}
        </div>
      ) : (
        <Empty title="没有找到匹配的字体" hint="试试缩短名称，或清空搜索查看本机字体。" />
      )}
    </Modal>
  )
}
