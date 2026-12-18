import {
  type ReactNode,
  type CSSProperties,
  type ComponentProps,
  type RefObject,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
} from 'react'
import {
  AnimatePresence,
  motion,
  useReducedMotion,
  animate,
  useMotionValue,
  useTransform,
} from 'motion/react'
import { Dialog, DropdownMenu as DD, Tooltip, Switch } from 'radix-ui'
import { useVirtualizer } from '@tanstack/react-virtual'
import { clampSize } from '@/lib/typography'
import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  CircleHelp,
  Download,
  FileCode2,
  FileSpreadsheet,
  FileText,
  Info,
  LoaderCircle,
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
import { useAZ, set, report, resolveAsk, wantIcon } from '@/lib/state'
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
export function Tip({ text }: { text: string }) {
  return (
    <IconButton className="small info-tip" label={text}>
      <CircleHelp size={15} />
    </IconButton>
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
  const reduced = useReducedMotion(),
    enabled = useAZ((s) => s.settings.motion)
  useEffect(() => {
    const controls = animate(n, value, { duration: reduced || !enabled ? 0 : 0.58, ease: easing })
    return () => controls.stop()
  }, [value, n, enabled, reduced])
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
export function Menu({
  children,
  items,
  align = 'end',
  side = 'bottom',
}: {
  children: ReactNode
  items: MenuItem[]
  align?: 'start' | 'end'
  side?: 'bottom' | 'right' | 'top'
}) {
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
          {items.map((it, i) =>
            it === '-' ? (
              <DD.Separator key={i} className="sep" />
            ) : (
              <DD.Item
                className={cn('menu-item', it.danger && 'danger-text')}
                key={i}
                disabled={it.disabled}
                onSelect={() => requestAnimationFrame(() => it.run())}
              >
                {it.icon && <it.icon size={16} />}
                <span>{it.label}</span>
                {it.hint && <kbd>{it.hint}</kbd>}
              </DD.Item>
            ),
          )}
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
  return (
    <motion.div className={cn('tabs', mini && 'mini')} role="group" aria-label="分类" layoutScroll>
      <div className="tab-list">
        {options.map(([v, label, count]) => (
          <button key={v} aria-pressed={value === v} onClick={() => change(v)}>
            {value === v && <motion.i layoutId={'cursor' + (cursorId ?? id)} aria-hidden="true" />}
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
  return (
    <div className="empty">
      <motion.div
        className="empty-icon"
        initial={{ scale: 0.82, y: 5 }}
        animate={{ scale: 1, y: 0 }}
        transition={spring}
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
    <div className="loading">
      <LoaderCircle size={20} className="spin" />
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
  const v = useVirtualizer({
    count: items.length,
    getScrollElement: () => ref.current,
    estimateSize: () => height,
    overscan: 6,
    getItemKey: (n) => itemKey(items[n]),
  })
  useEffect(() => {
    if (ref.current) ref.current.scrollTop = 0
  }, [reset])
  useEffect(() => {
    v.measure()
  }, [height])
  return (
    <div className={cn('vlist', className)} ref={ref}>
      <div style={{ height: v.getTotalSize(), position: 'relative' }}>
        {v.getVirtualItems().map((row) => (
          <div
            key={row.key}
            style={{
              position: 'absolute',
              top: 0,
              left: 0,
              width: '100%',
              height: row.size,
              transform: `translateY(${row.start}px)`,
            }}
          >
            {render(items[row.index], row.index)}
          </div>
        ))}
      </div>
    </div>
  )
}
// Radix portals hide the previous screen. Park keyboard focus before that
// happens and restore it only if the original trigger still owns the screen.
export function useReturnFocus(open: boolean) {
  const previous = useRef<HTMLElement | null>(null)
  useLayoutEffect(() => {
    if (!open) return
    const el = document.activeElement
    if (el instanceof HTMLElement && el !== document.body) {
      previous.current = el
      el.blur()
    } else previous.current = null
  }, [open])
  return (event: Event) => {
    event.preventDefault()
    const el = previous.current
    if (!el?.isConnected || el.closest('[aria-hidden=true],[inert]') || el.matches(':disabled')) return
    const active = document.activeElement
    if (active && active !== document.body && active !== el) return
    const dialog = Array.from(document.querySelectorAll('[role=dialog],[role=alertdialog]')).at(-1)
    if (!dialog || dialog.contains(el)) el.focus({ preventScroll: true })
  }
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
  const systemReduced = useReducedMotion()
  const reduce = !useAZ((s) => s.settings.motion) || systemReduced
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
            onCloseAutoFocus={giveBack}
            onOpenAutoFocus={(e) => {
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
              transition={reduce ? { duration: 0 } : spring}
              initial={side ? { x: 80, opacity: 0 } : { y: 16, scale: 0.975, opacity: 0 }}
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

export function Overlays() {
  const busy = useAZ((s) => s.busy),
    ask = useAZ((s) => s.confirm),
    toast = useAZ((s) => s.toast)
  const afterAsk = useReturnFocus(!!ask)
  const afterTask = useReturnFocus(!!busy)
  return (
    <>
      <AlertDialog
        open={!!ask}
        onOpenChange={(open) => {
          if (!open) resolveAsk(false)
        }}
      >
        {ask && (
          <AlertDialogContent className="confirmation" onCloseAutoFocus={afterAsk}>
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
              onCloseAutoFocus={afterTask}
              onEscapeKeyDown={(e) => e.preventDefault()}
              onInteractOutside={(e) => e.preventDefault()}
            >
              <motion.div
                key="busy"
                aria-label={busy.title}
                className="busy-scrim"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.14, delay: 0.12 }}
              >
                <motion.div
                  className="busy-box"
                  initial={{ scale: 0.94 }}
                  animate={{ scale: 1 }}
                  transition={spring}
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
                  <div className="progress-rail">
                    <motion.div
                      className={busy.total ? '' : 'indeterminate'}
                      animate={{
                        width: busy.total ? Math.min(100, (busy.done / busy.total) * 100) + '%' : '32%',
                      }}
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
        {toast && (
          <motion.div
            role="status"
            key={toast.key}
            className={cn('toast', toast.error && 'error-toast')}
            initial={{ opacity: 0, y: 25, scale: 0.93 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 10 }}
            transition={spring}
          >
            {toast.error ? <AlertCircle size={18} /> : <CheckCircle2 size={18} />}
            <span>{toast.text}</span>
            <button aria-label="关闭通知" onClick={() => set({ toast: undefined })}>
              <X size={14} />
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </>
  )
}
