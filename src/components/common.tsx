import {
  type ReactNode,
  type CSSProperties,
  type ComponentProps,
  type RefObject,
  memo,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
} from 'react'
import { AnimatePresence, motion, useIsPresent, animate, useMotionValue, useTransform } from 'motion/react'
import { Dialog, DropdownMenu as DD, Tooltip, Switch } from 'radix-ui'
import { useVirtualizer } from '@tanstack/react-virtual'
import { clampSize } from '@/lib/typography'
import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  Download,
  FileCode2,
  FileSpreadsheet,
  FileText,
  Info,
  Search,
  SearchX,
  ShieldCheck,
  X,
  type LucideIcon,
} from 'lucide-react'
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogTitle,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogCancel,
  AlertDialogAction,
} from './ui/alert-dialog'
import { Button } from './ui/button'
import { Input } from './ui/input'
import { cn, initials } from '@/lib/utils'
import { useAZ, get, set, report, resolveAsk, wantIcon } from '@/lib/state'
import { useMotionEnabled } from '@/lib/appearance'
import { LiquidMark } from './Activity'
import { cancel } from '@/lib/api'
import type { AppInfo } from '@/lib/types'
import logo from '../assets/appzero.svg'
export { Button, Input, logo }
export { Checkbox } from './ui/checkbox'

export const spring = { type: 'spring', stiffness: 420, damping: 35, mass: 0.9 } as const
export const easing = [0.2, 0.8, 0.2, 1] as const
export function IconButton({
  label,
  children,
  className,
  ...props
}: ComponentProps<'button'> & { label: string }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>
        <button type="button" aria-label={label} className={cn('icon-btn', className)} {...props}>
          {children}
        </button>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content className="tip" sideOffset={6} collisionPadding={8}>
          {label}
          <Tooltip.Arrow className="tip-arrow" />
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}
export function Glyph({ app, size = 36 }: { app: AppInfo; size?: number }) {
  const src = useAZ((s) => s.images[app.id])
  useEffect(() => wantIcon(app.id), [app.id])
  const hue = [222, 259, 158, 194, 33, 333, 348, 211, 178][
    [...app.name].reduce((a, c) => a + c.charCodeAt(0), 0) % 9
  ]
  const style = {
    width: size,
    height: size,
    '--hue': hue,
    fontSize: Math.round(size * 0.38),
  } as CSSProperties
  return (
    <span aria-hidden className={cn('app-glyph', src ? 'has-icon' : 'monogram')} style={style}>
      {src ? <img alt="" src={src} draggable={false} /> : initials(app.name)}
    </span>
  )
}
export function Count({ value }: { value: number }) {
  const n = useMotionValue(0),
    display = useTransform(n, (v) => Math.round(v).toLocaleString('zh-CN'))
  const enabled = useMotionEnabled()
  useEffect(() => {
    if (!enabled) {
      n.set(value)
      return
    }
    const controls = animate(n, value, { duration: 0.44, ease: easing })
    return () => controls.stop()
  }, [value, n, enabled])
  return <motion.span className="num">{display}</motion.span>
}
export function SearchField({
  value,
  onChange,
  placeholder = '搜索',
  hotkey = false,
  inputRef,
  className,
}: {
  value: string
  onChange: (s: string) => void
  placeholder?: string
  hotkey?: boolean
  inputRef?: RefObject<HTMLInputElement | null>
  className?: string
}) {
  const ref = useRef<HTMLInputElement>(null)
  const field = inputRef || ref
  useEffect(() => {
    if (!hotkey) return
    const fn = (e: KeyboardEvent) => {
      if (
        e.ctrlKey &&
        ['k', 'f'].includes(e.key.toLowerCase()) &&
        !document.querySelector('[role="dialog"],[role="alertdialog"]')
      ) {
        e.preventDefault()
        field.current?.focus()
        field.current?.select()
      }
    }
    document.addEventListener('keydown', fn)
    return () => document.removeEventListener('keydown', fn)
  }, [hotkey, field])
  return (
    <div className={cn('searchbox', className)}>
      <Search size={17} />
      <input
        aria-label={placeholder}
        ref={field}
        type="text"
        value={value}
        autoComplete="off"
        spellCheck={false}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && value) {
            e.stopPropagation()
            onChange('')
          }
        }}
        placeholder={placeholder}
      />
      {value ? (
        <button
          className="clear-search"
          type="button"
          aria-label="清空搜索"
          onClick={() => {
            onChange('')
            field.current?.focus()
          }}
        >
          <X size={14} />
        </button>
      ) : hotkey ? (
        <kbd>Ctrl K</kbd>
      ) : null}
    </div>
  )
}
export function Header({
  title,
  subtitle,
  actions,
  children,
}: {
  title: string
  subtitle?: ReactNode
  actions?: ReactNode
  children?: ReactNode
}) {
  return (
    <div className="page-heading">
      <div className="heading-text">
        <div className="row gap-2.5">
          <h1>{title}</h1>
          {children}
        </div>
        {subtitle && <div className="subtitle">{subtitle}</div>}
      </div>
      <div className="row gap-2 heading-actions">{actions}</div>
    </div>
  )
}
export type MenuItem =
  | { label: string; icon?: LucideIcon; run: () => void; danger?: boolean; disabled?: boolean; hint?: string }
  | '-'
type MenuSource = MenuItem[] | (() => MenuItem[])
// Create actions and icons only for the open portal, never for every closed
// overflow button that enters a scrolling list.
function MenuItems({ items, select }: { items: MenuSource; select: (run: () => void) => void }) {
  const entries = typeof items === 'function' ? items() : items
  return entries.map((it, i) =>
    it === '-' ? (
      <DD.Separator key={i} className="sep" />
    ) : (
      <DD.Item
        className={cn('menu-item', it.danger && 'danger-text')}
        key={i}
        disabled={it.disabled}
        onSelect={() => select(it.run)}
      >
        {it.icon && <it.icon size={16} />}
        <span>{it.label}</span>
        {it.hint && <kbd>{it.hint}</kbd>}
      </DD.Item>
    ),
  )
}
export function Menu({
  children,
  items,
  align = 'end',
  side = 'bottom',
}: {
  children: ReactNode
  items: MenuSource
  align?: 'start' | 'end'
  side?: 'bottom' | 'right' | 'top'
}) {
  // A portal lives outside the outgoing inert page. Retire it at once, including
  // an action deferred by one frame to let Radix restore trigger focus.
  const present = useIsPresent()
  const actionFrame = useRef(0)
  useLayoutEffect(() => () => cancelAnimationFrame(actionFrame.current), [present])
  if (!present) return children
  return (
    <DD.Root modal={false}>
      <DD.Trigger asChild>{children}</DD.Trigger>
      <DD.Portal>
        <DD.Content
          collisionPadding={10}
          side={side}
          className="menu"
          align={align}
          sideOffset={5}
          onCloseAutoFocus={(e) => {
            if (document.querySelector('[role=dialog]')) e.preventDefault()
          }}
        >
          <MenuItems
            items={items}
            select={(run) => {
              const page = get().page
              actionFrame.current = requestAnimationFrame(() => {
                if (get().page === page) run()
              })
            }}
          />
        </DD.Content>
      </DD.Portal>
    </DD.Root>
  )
}
export function Export({
  type,
  id,
  ids,
  small = false,
}: {
  type: 'apps' | 'history' | 'plan' | 'trace'
  id?: string
  ids?: string[]
  small?: boolean
}) {
  return (
    <Menu
      items={(['csv', 'html', 'xml'] as const).map((k, i) => ({
        label: ['CSV 表格', 'HTML 报告', 'XML 数据'][i],
        icon: [FileSpreadsheet, FileText, FileCode2][i],
        run: () => report(type, k, id, ids),
      }))}
    >
      <Button
        variant="outline"
        size={small ? 'icon' : 'default'}
        aria-label="导出"
        title={ids?.length === 0 ? '当前列表为空' : '导出'}
        disabled={ids?.length === 0}
      >
        <Download />
        {!small && (
          <>
            导出
            <ChevronDown size={13} />
          </>
        )}
      </Button>
    </Menu>
  )
}
export function Tabs<T extends string>({
  value,
  options,
  change,
  mini = false,
  cursorId,
}: {
  value: T
  options: readonly (readonly [T, string, number?])[]
  change: (s: T) => void
  mini?: boolean
  cursorId?: string
}) {
  const id = useId()
  const animated = useMotionEnabled()
  return (
    <motion.div className={cn('tabs', mini && 'mini')} role="group" aria-label="分类" layoutScroll>
      <div className="tab-list">
        {options.map(([v, label, count]) => (
          <button key={v} aria-pressed={value === v} onClick={() => change(v)}>
            {value === v && (
              <motion.i
                layoutId={animated ? 'cursor' + (cursorId ?? id) : undefined}
                transition={{ layout: { type: 'spring', stiffness: 565, damping: 35, mass: 0.7 } }}
                aria-hidden="true"
              />
            )}
            <span>{label}</span>
            {count != null && <small>{count}</small>}
          </button>
        ))}
      </div>
    </motion.div>
  )
}
export function Toggle({
  checked,
  change,
  label,
  disabled = false,
}: {
  checked: boolean
  change: (b: boolean) => void
  label: string
  disabled?: boolean
}) {
  return (
    <Switch.Root
      aria-label={label}
      checked={checked}
      disabled={disabled}
      onCheckedChange={change}
      className="switch"
    >
      <Switch.Thumb />
    </Switch.Root>
  )
}
export function Pill({
  tone = '',
  children,
}: {
  tone?: 'good' | 'warn' | 'err' | 'brand' | ''
  children: ReactNode
}) {
  return <span className={cn('pill', tone)}>{children}</span>
}
export function Empty({
  icon: Icon = SearchX,
  title,
  hint,
  children,
}: {
  icon?: LucideIcon
  title: string
  hint?: string
  children?: ReactNode
}) {
  const animated = useMotionEnabled()
  return (
    <div className="empty">
      <motion.div
        className="empty-icon"
        initial={animated ? { scale: 0.85, y: 6 } : false}
        animate={{ scale: 1, y: 0 }}
        transition={animated ? { ...spring, damping: 23 } : { duration: 0 }}
      >
        <Icon size={27} />
      </motion.div>
      <strong>{title}</strong>
      {hint && <p>{hint}</p>}
      {children}
    </div>
  )
}
export function Loading({ text = '读取中…' }: { text?: string }) {
  return (
    <div className="loading" role="status">
      <LiquidMark />
      {text}
    </div>
  )
}
export function Note({
  children,
  tone = '',
  className,
}: {
  children: ReactNode
  tone?: 'warn' | 'err' | 'good' | ''
  className?: string
}) {
  const Icon = tone === 'good' ? ShieldCheck : tone ? AlertCircle : Info
  return (
    <div className={cn('note', tone, className)}>
      <Icon size={16} />
      <div>{children}</div>
    </div>
  )
}
function ListRow<T>({
  item,
  index,
  top,
  height,
  render,
}: {
  item: T
  index: number
  top: number
  height: number
  render: (item: T, index: number) => ReactNode
}) {
  return (
    <div
      style={{
        position: 'absolute',
        top: 0,
        left: 0,
        width: '100%',
        height,
        transform: `translateY(${top}px)`,
      }}
    >
      {render(item, index)}
    </div>
  )
}
// Scroll events change the window of rows, not the controls in overlapping rows.
const VisibleRow = memo(ListRow) as typeof ListRow

export function VirtualList<T>({
  items,
  itemKey,
  render,
  height = 62,
  className,
  reset,
}: {
  items: T[]
  itemKey: (i: T) => string
  render: (i: T, index: number) => ReactNode
  height?: number
  className?: string
  reset?: string
}) {
  const ref = useRef<HTMLDivElement>(null)
  const size = useAZ((s) => clampSize(s.settings.fontSize))
  height = Math.ceil(height * (1 + Math.max(0, size - 14) * 0.058))
  // All rows here have a fixed height. Cache their measurements by index
  // and keep item identity on the React element, where focus/state matter.
  const v = useVirtualizer({
    count: items.length,
    getScrollElement: () => ref.current,
    estimateSize: () => height,
    overscan: 6,
  })
  useLayoutEffect(() => {
    if (ref.current) ref.current.scrollTop = 0
  }, [reset])
  const measuredHeight = useRef(height)
  useLayoutEffect(() => {
    if (measuredHeight.current !== height) {
      measuredHeight.current = height
      v.measure()
    }
  }, [height, v])
  return (
    <div className={cn('vlist', className)} ref={ref}>
      <div style={{ height: v.getTotalSize(), position: 'relative' }}>
        {v.getVirtualItems().map((row) => (
          <VisibleRow
            key={itemKey(items[row.index])}
            item={items[row.index]}
            index={row.index}
            top={row.start}
            height={row.size}
            render={render}
          />
        ))}
      </div>
    </div>
  )
}
// A preview can replace its parent, or just cover it. Remember the chain of
// triggers so closing it returns to the nearest one that still owns the UI.
const dialogTriggers = new WeakMap<HTMLElement, HTMLElement[]>()
const dialogSelector = '[role=dialog],[role=alertdialog]'
let taskOrigin: HTMLElement[] | undefined

export function useReturnFocus(open: boolean, isTask = false) {
  const previous = useRef<HTMLElement[]>([])
  useLayoutEffect(() => {
    if (!open) return
    const el = document.activeElement
    const direct = el instanceof HTMLElement && el !== document.body ? el : null
    const parent = direct?.closest<HTMLElement>(dialogSelector)
    const chain = parent ? dialogTriggers.get(parent) : undefined
    previous.current =
      direct && !direct.closest('.busy-scrim')
        ? [direct, ...(chain ?? []).filter((item) => item.isConnected)]
        : [...(taskOrigin ?? [])]
    direct?.blur()
    if (!isTask) return
    // A task and its result may swap portals before Radix restores focus.
    const origin = previous.current
    taskOrigin = origin
    return () => {
      requestAnimationFrame(() => {
        if (taskOrigin === origin) taskOrigin = undefined
      })
    }
  }, [open, isTask])
  const onOpenAutoFocus = (event: Event) => {
    if (event.currentTarget instanceof HTMLElement) dialogTriggers.set(event.currentTarget, previous.current)
  }
  const onCloseAutoFocus = (event: Event) => {
    event.preventDefault()
    const dialog = Array.from(document.querySelectorAll(dialogSelector)).at(-1)
    const active = document.activeElement
    if (active && active !== document.body && active !== dialog) return
    const target = previous.current.find(
      (el) =>
        el.isConnected &&
        !el.closest('[aria-hidden=true],[inert]') &&
        !el.matches(':disabled') &&
        (!dialog || dialog.contains(el)) &&
        el.getClientRects().length > 0,
    )
    target?.focus({ preventScroll: true })
  }
  return { onOpenAutoFocus, onCloseAutoFocus }
}

export function Modal({
  title,
  subtitle,
  children,
  close,
  footer,
  wide,
  side,
  className,
  staticView = false,
}: {
  title: ReactNode
  subtitle?: ReactNode
  children: ReactNode
  close: () => void
  footer?: ReactNode
  wide?: boolean
  side?: boolean
  className?: string
  staticView?: boolean
}) {
  const reduce = !useMotionEnabled()
  const present = useIsPresent()
  const giveBack = useReturnFocus(true)
  return (
    <Dialog.Root
      open
      onOpenChange={(v) => {
        if (!v && !staticView) close()
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay asChild>
          <motion.div
            className="scrim"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.14 }}
          />
        </Dialog.Overlay>
        <div className={cn('modal-holder', side && 'at-side')}>
          <Dialog.Content
            asChild
            aria-describedby={undefined}
            onCloseAutoFocus={giveBack.onCloseAutoFocus}
            onOpenAutoFocus={(e) => {
              giveBack.onOpenAutoFocus(e)
              e.preventDefault()
              const el = e.currentTarget as HTMLElement
              el.focus({ preventScroll: true })
            }}
            onInteractOutside={(e) => {
              if (staticView || document.querySelector('[role="alertdialog"],.busy-scrim')) e.preventDefault()
            }}
            onEscapeKeyDown={(e) => {
              if (
                staticView ||
                document.querySelector('.busy-scrim') ||
                (e.target instanceof HTMLInputElement && e.target.closest('.searchbox') && e.target.value)
              )
                e.preventDefault()
            }}
          >
            <motion.div
              className={cn('modal', wide && 'wide', side && 'drawer', className)}
              inert={!present}
              transition={reduce ? { duration: 0 } : { ...spring, opacity: { duration: 0.16, ease: easing } }}
              initial={reduce ? false : side ? { x: 76, opacity: 0 } : { y: 15, scale: 0.965, opacity: 0 }}
              animate={{ x: 0, y: 0, scale: 1, opacity: 1 }}
              exit={{
                ...(side ? { x: 70 } : { y: 9, scale: 0.985 }),
                opacity: 0,
                transition: { duration: reduce ? 0 : 0.14, ease: 'easeIn' },
              }}
            >
              <div className="modal-head">
                <div className="grow min-w-0">
                  <Dialog.Title asChild>
                    <div className="modal-title">{title}</div>
                  </Dialog.Title>
                  {subtitle && <div className="subtitle">{subtitle}</div>}
                </div>
                {!staticView && (
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label="关闭"
                    title="关闭 (Esc)"
                    onClick={close}
                  >
                    <X size={18} />
                  </button>
                )}
              </div>
              <div className="modal-body">{children}</div>
              {footer && <div className="modal-foot">{footer}</div>}
            </motion.div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function Notice({ text, error, id }: { text: string; error: boolean; id: string }) {
  const present = useIsPresent()
  const animated = useMotionEnabled()
  const dissolve = animated && !present && !error
  return (
    <motion.div
      role={present ? (error ? 'alert' : 'status') : undefined}
      inert={!present}
      layout={animated ? 'size' : false}
      className={cn('toast', error && 'error-toast')}
      data-dissolve={dissolve || undefined}
      initial={animated ? { opacity: 0, y: -8, scale: 0.85 } : false}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{
        opacity: 0,
        transition: { duration: animated ? (error ? 0.13 : 0.34) : 0, ease: [0.8, 0, 1, 0.2] },
      }}
      transition={animated ? { ...spring, damping: 28, opacity: { duration: 0.14 } } : { duration: 0 }}
    >
      <div className="notice-content">
        {error ? <AlertCircle size={18} /> : <CheckCircle2 size={18} />}
        <span key={id}>{text}</span>
        <button aria-label="关闭通知" onClick={() => set({ toast: undefined })}>
          <X size={14} />
        </button>
      </div>
      {dissolve && (
        <div className="notice-particles" aria-hidden>
          {Array.from({ length: 18 }, (_, i) => (
            <i
              key={i}
              style={
                {
                  left: ((i + 0.5) * 100) / 18 + '%',
                  top: 26 + ((i * 19) % 52) + '%',
                  '--drift': ((i * 17) % 21) - 10 + 'px',
                  '--rise': -16 - ((i * 23) % 27) + 'px',
                  animationDelay: i * 6 + 'ms',
                } as CSSProperties
              }
            />
          ))}
        </div>
      )}
    </motion.div>
  )
}

export function Overlays() {
  const animated = useMotionEnabled()
  const busy = useAZ((s) => s.busy),
    ask = useAZ((s) => s.confirm),
    toast = useAZ((s) => s.toast)
  const afterAsk = useReturnFocus(!!ask)
  const afterTask = useReturnFocus(!!busy, true)
  return (
    <>
      <AlertDialog
        open={!!ask}
        onOpenChange={(open) => {
          if (!open) resolveAsk(false)
        }}
      >
        {ask && (
          <AlertDialogContent className="confirmation" {...afterAsk}>
            <AlertDialogTitle className="row gap-2">
              {ask.danger ? (
                <AlertCircle size={21} className="danger-text" />
              ) : (
                <ShieldCheck size={21} className="brand-text" />
              )}
              {ask.title}
            </AlertDialogTitle>
            <AlertDialogDescription asChild>
              <div className="confirm-text">{ask.description}</div>
            </AlertDialogDescription>
            <AlertDialogFooter>
              <AlertDialogCancel onClick={() => resolveAsk(false)}>取消</AlertDialogCancel>
              <AlertDialogAction
                variant={ask.danger ? 'destructive' : 'default'}
                onClick={() => resolveAsk(true)}
              >
                {ask.ok}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        )}
      </AlertDialog>
      {busy && (
        <Dialog.Root open>
          <Dialog.Portal>
            <Dialog.Content
              asChild
              aria-describedby={undefined}
              {...afterTask}
              onEscapeKeyDown={(e) => e.preventDefault()}
              onInteractOutside={(e) => e.preventDefault()}
            >
              <motion.div
                key="busy"
                aria-label={busy.title}
                className="busy-scrim"
                initial={animated ? { opacity: 0 } : false}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={animated ? { duration: 0.13, delay: 0.09 } : { duration: 0 }}
              >
                <motion.div
                  className="busy-box"
                  initial={animated ? { scale: 0.93, y: 8 } : false}
                  animate={{ scale: 1, y: 0 }}
                  transition={animated ? { ...spring, delay: 0.07 } : { duration: 0 }}
                >
                  <div className="row gap-3">
                    <div className="spinner-mark">
                      <img src={logo} alt="" />
                    </div>
                    <div className="min-w-0 grow">
                      <Dialog.Title asChild>
                        <strong>{busy.stage || busy.title}</strong>
                      </Dialog.Title>
                      <p className="ellipsis" title={busy.detail}>
                        {busy.canceling ? '正在安全停止…' : busy.detail || '请稍候'}
                      </p>
                    </div>
                    {busy.done > 0 && (
                      <small className="num">
                        {busy.done.toLocaleString()}
                        {busy.total > 0 ? ' / ' + busy.total : ''}
                      </small>
                    )}
                  </div>
                  <div
                    className="progress-rail"
                    role="progressbar"
                    aria-label={busy.title}
                    aria-valuenow={
                      busy.total > 0 ? Math.round(Math.min(1, busy.done / busy.total) * 100) : undefined
                    }
                  >
                    <motion.div
                      className={busy.total ? '' : 'indeterminate'}
                      style={{ width: busy.total ? '100%' : '32%', originX: 0 }}
                      initial={false}
                      animate={{ scaleX: busy.total ? Math.min(1, busy.done / busy.total) : 1 }}
                      transition={{ duration: animated ? 0.18 : 0, ease: easing }}
                    />
                  </div>
                  {busy.cancelable && (
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={busy.canceling}
                      onClick={() => {
                        set({ busy: { ...busy, canceling: true } })
                        cancel(busy.token)
                      }}
                    >
                      停止操作
                    </Button>
                  )}
                </motion.div>
              </motion.div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      )}
      <AnimatePresence>
        {toast && <Notice text={toast.text} error={toast.error} id={toast.key} />}
      </AnimatePresence>
    </>
  )
}
