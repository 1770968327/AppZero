import { Suspense, lazy, useEffect, useLayoutEffect, useState, type ComponentType } from 'react'
import { createRoot } from 'react-dom/client'
import { AnimatePresence, MotionConfig, motion, useIsPresent } from 'motion/react'
import { Tooltip } from 'radix-ui'
import {
  AppWindow,
  ChartPie,
  Clapperboard,
  FolderSync,
  FolderOpen,
  Gamepad2,
  History,
  LayoutGrid,
  Minus,
  Moon,
  PanelTop,
  ScanSearch,
  Settings,
  Square,
  Sun,
  X,
  ChevronDown,
  Copy,
  MousePointer2,
  HardDriveDownload,
  type LucideIcon,
} from 'lucide-react'
import {
  useAZ,
  get,
  go,
  set,
  boot,
  fail,
  inspectDrop,
  browse,
  selectWindow,
  stopMonitor,
  ask,
} from './lib/state'
import type { Page, Trace } from './lib/types'
import { win, call } from './lib/api'
import { deferredView } from './lib/deferredView'
import { attachVideoTimer } from './lib/videoTimer'
import { attachVideoSearch, useVideoSearch } from './lib/videoSearch'
import { SearchSlot } from './components/VideoSearchSlot'
import { attachExitGuard } from './lib/exit'
import { useTypography } from './lib/typography'
import { toggleTheme, useDarkMode, useMotionEnabled } from './lib/appearance'
import { finishThemeChange } from './lib/mirrorTheme'
import { listen } from '@tauri-apps/api/event'
import { receiveLaunch } from './lib/state'
import { Overlays, Menu, spring, IconButton, easing, Pill } from './components/common'
import { SidebarBrand } from './components/SidebarBrand'
import { LiquidMark, WindowActivity } from './components/Activity'
import { DropArt } from './components/artwork'
import { navPage, sections } from './components/SectionHeader'
import { InspectDialogs } from './components/Inspect'
import { RegistrationDialog } from './components/Registration'
import { PlanDialogs } from './components/Plan'
import Library, { libraryFocus } from './pages/Library'
import './pages/SystemTools.css'
import './pages/Recovery.css'
import './style.css'
import './tools.css'
import './pages/Games.css'
import './interaction.css'

const ReleaseNotes = lazy(() => import('./components/ReleaseNotes'))
function pageModule(load: () => Promise<{ default: ComponentType }>) {
  return deferredView(
    async () => (await load()).default,
    <div className="loading" role="status">
      <LiquidMark />
      正在打开…
    </div>,
  )
}
const views: Record<Exclude<Page, 'library'>, ReturnType<typeof pageModule>> = {
  mods: pageModule(() => import('./pages/Games')),
  videos: pageModule(() => import('./pages/Videos')),
  discover: pageModule(() => import('./pages/Discovery')),
  space: pageModule(() => import('./pages/Space')),
  startup: pageModule(() => import('./pages/Startup')),
  transfer: pageModule(() => import('./pages/Transfer')),
  settings: pageModule(() => import('./pages/Settings')),
  monitor: pageModule(() => import('./pages/Monitor')),
  vault: pageModule(() => import('./pages/Vault')),
  history: pageModule(() => import('./pages/History')),
}
function preloadPages() {
  if (!window.requestIdleCallback) return
  const queue = Object.values(views)
  const resume = () => {
    idle = requestIdleCallback(next)
  }
  const next = () => {
    if (document.hidden) {
      document.addEventListener('visibilitychange', resume, { once: true })
      return
    }
    queue.shift()?.preload()
    if (queue.length) resume()
  }
  let idle = requestIdleCallback(next)
  return () => {
    cancelIdleCallback(idle)
    document.removeEventListener('visibilitychange', resume)
  }
}
const nav: [Page, string, LucideIcon][] = [
  ['library', sections.library.title, LayoutGrid],
  ['discover', '残留扫描', ScanSearch],
  ['mods', '游戏与 MOD', Gamepad2],
  ['videos', '视频管理', Clapperboard],
  ['space', '空间分析', ChartPie],
  ['startup', '启动与后台', PanelTop],
  ['vault', sections.vault.title, History],
  ['transfer', '搬家与备份', FolderSync],
]
// Alt+0 through Alt+9 are stable destinations, independent of sidebar order.
const shortcuts: Page[] = [
  'videos',
  'library',
  'discover',
  'mods',
  'space',
  'monitor',
  'startup',
  'vault',
  'history',
  'transfer',
]
function Sidebar({ drag, dark }: { drag: boolean; dark: boolean }) {
  const animate = useMotionEnabled()
  const page = useAZ((s) => navPage(s.page)),
    watching = useAZ((s) => !!s.activeTrace),
    searching = useVideoSearch((s) => s.active),
    version = useAZ((s) => s.info?.version)
  useEffect(() => {
    document.querySelector('.sidebar nav [aria-current="page"]')?.scrollIntoView({
      block: 'nearest',
      inline: 'nearest',
    })
  }, [page])
  const link = ([id, label, Icon]: [Page, string, LucideIcon]) => (
    <button
      type="button"
      key={id}
      id={'nav-' + id}
      aria-current={page === id ? 'page' : undefined}
      className="nav-btn"
      onPointerEnter={id === 'library' ? undefined : views[id].preload}
      onFocus={id === 'library' ? undefined : views[id].preload}
      onClick={() => go(id)}
      title={label}
    >
      {page === id && (
        <motion.div
          className="nav-active"
          layoutId={id === 'settings' || !animate ? undefined : 'current-nav'}
          transition={{ layout: { type: 'spring', stiffness: 540, damping: 40, mass: 0.8 } }}
          aria-hidden="true"
        />
      )}
      {page === id && (
        <motion.i
          aria-hidden
          className="nav-track"
          layoutId={id === 'settings' || !animate ? undefined : 'nav-track'}
          transition={{ layout: { type: 'spring', stiffness: 450, damping: 25, mass: 0.65 } }}
        />
      )}
      <Icon size={18} strokeWidth={page === id ? 2.15 : 1.8} />
      <span>{label}</span>
      {id === 'library' && watching && <span className="live-dot" aria-hidden="true" />}
      {id === 'videos' && searching && <span className="vs-dot" aria-hidden="true" />}
    </button>
  )
  return (
    <aside className="sidebar">
      <SidebarBrand />
      <motion.nav aria-label="主导航" layoutScroll>
        <div className="nav-list">
          <div className="nav-group">应用与文件</div>
          {nav.slice(0, 5).map(link)}
          <div className="nav-group second">系统工具</div>
          {nav.slice(5).map(link)}
        </div>
      </motion.nav>
      <div className="spacer" />
      <SearchSlot>
        <Menu
          align="start"
          side="top"
          items={[
            { label: '选择 EXE 或快捷方式', icon: AppWindow, run: () => browse('any') },
            { label: '选择文件夹', icon: FolderOpen, run: () => browse('folder') },
            { label: '从窗口定位', icon: MousePointer2, run: selectWindow },
            { label: '打开 ME3 配置', icon: Gamepad2, run: () => browse('me3') },
          ]}
        >
          <motion.button
            className="drop-zone"
            aria-label="拖入识别或选择文件"
            whileHover={animate ? 'up' : undefined}
            whileTap={animate ? { scale: 0.97 } : undefined}
          >
            <DropArt active={drag} />
            <HardDriveDownload className="compact-drop" size={19} />
            <strong>
              拖入识别
              <ChevronDown size={13} />
            </strong>
            <span>EXE、快捷方式或文件夹</span>
          </motion.button>
        </Menu>
      </SearchSlot>
      <div className="side-base">
        {link(['settings', '偏好设置', Settings])}
        {version && (
          <Suspense fallback={<span className="version">v{version}</span>}>
            <ReleaseNotes key={version} version={version} dark={dark} />
          </Suspense>
        )}
      </div>
    </aside>
  )
}

function Titlebar({ dark }: { dark: boolean }) {
  const [max, setMax] = useState(false)
  const info = useAZ((s) => s.info)
  const animate = useMotionEnabled()
  useEffect(() => {
    if (!win) return
    const update = () => win!.isMaximized().then(setMax).catch(fail)
    update()
    const un = win.onResized(update)
    return () => {
      un.then((fn) => fn())
    }
  }, [])
  return (
    <div className="titlebar" data-tauri-drag-region>
      {info?.lab && <Pill tone="warn">隔离测试</Pill>}
      <WindowActivity />
      <IconButton label="从运行窗口定位软件" onClick={selectWindow}>
        <MousePointer2 size={16} />
      </IconButton>
      <IconButton
        label={dark ? '切换浅色' : '切换深色'}
        onClick={(event) => toggleTheme(event.currentTarget)}
      >
        <motion.span
          key={String(dark)}
          initial={animate ? { rotate: -42, scale: 0.84 } : false}
          animate={{ rotate: 0, scale: 1 }}
          transition={animate ? { ...spring, damping: 21 } : { duration: 0 }}
        >
          {dark ? <Sun size={17} /> : <Moon size={16} />}
        </motion.span>
      </IconButton>
      <div className="window-divider" />
      <button className="win-btn" aria-label="最小化" onClick={() => win?.minimize().catch(fail)}>
        <Minus size={16} />
      </button>
      <button
        className="win-btn"
        aria-label={max ? '向下还原' : '最大化'}
        onClick={() => win?.toggleMaximize().catch(fail)}
      >
        {max ? <Copy size={13} /> : <Square size={13} />}
      </button>
      <button className="win-btn close-win" aria-label="退出轻卸" onClick={() => win?.close().catch(fail)}>
        <X size={17} />
      </button>
    </div>
  )
}

function visitFromShortcut(page: Page) {
  const from = document.activeElement
  go(page)
  // The page exists even when its lazy module hasn't loaded yet. Let Tab
  // enter the new content without activating the first action on Enter.
  requestAnimationFrame(() => {
    const focused = document.activeElement
    if (get().page !== page || (focused !== from && focused !== document.body)) return
    document.querySelector<HTMLElement>('.page:not([inert])')?.focus({ preventScroll: true })
  })
}

function useShell() {
  const [drag, setDrag] = useState(false)
  const loading = useAZ((s) => s.loading)
  useEffect(() => {
    // Let the initial inventory and fonts use the WebView bridge first.
    // Hover and keyboard focus can still request a specific view at any time.
    if (!loading) return preloadPages()
  }, [loading])
  useEffect(() => {
    initialInventory.then(() => {
      if (win) receiveLaunch(libraryFocus)
    })
    const newLaunch = win && listen('app-intent', () => receiveLaunch(libraryFocus))
    const tray =
      win &&
      listen<string>('trace-tray', async (event) => {
        if (!get().activeTrace || get().busy || get().confirm || get().queueRunning) return
        go('monitor')
        if (
          event.payload === 'finish' &&
          (await ask('结束跟踪并保存？', '外部安装程序仍可继续运行。', '结束并保存'))
        )
          await stopMonitor()
      })
    const drop = win?.onDragDropEvent(({ payload }) => {
      if (document.querySelector('[role="dialog"],[role="alertdialog"]')) {
        setDrag(false)
        return
      }
      setDrag(payload.type === 'enter' || payload.type === 'over')
      if (payload.type === 'drop') inspectDrop(payload.paths)
    })
    const archive = attachVideoTimer()
    const detachSearch = attachVideoSearch()
    const detachExitGuard = attachExitGuard(archive.stop)
    const hotkey = (e: KeyboardEvent) => {
      if (document.querySelector('[role=dialog],[role=alertdialog]')) return
      if (e.ctrlKey && e.key.toLowerCase() === 'o') {
        e.preventDefault()
        browse('any')
      }
      if (e.ctrlKey && e.key === ',') {
        e.preventDefault()
        visitFromShortcut('settings')
      }
      if (e.ctrlKey && e.key.toLowerCase() === 'l') {
        e.preventDefault()
        selectWindow()
      }
      if (e.altKey && !e.ctrlKey && /^[0-9]$/.test(e.key)) {
        e.preventDefault()
        visitFromShortcut(shortcuts[Number(e.key)])
      }
    }
    window.addEventListener('keydown', hotkey)
    window.addEventListener('contextmenu', prevent)
    function prevent(e: MouseEvent) {
      if (!(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement))
        e.preventDefault()
    }
    return () => {
      newLaunch?.then((f) => f())
      tray?.then((f) => f())
      drop?.then((f) => f())
      archive.detach()
      detachSearch()
      detachExitGuard?.()
      window.removeEventListener('keydown', hotkey)
      window.removeEventListener('contextmenu', prevent)
    }
  }, [])
  const active = useAZ((s) => s.activeTrace?.id)
  useEffect(() => {
    if (!active) return
    let waiting = false
    const timer = window.setInterval(async () => {
      if (waiting) return
      waiting = true
      try {
        const status = await call<Trace | null>({ op: 'status' })
        if (get().activeTrace?.id !== active) return
        if (status) {
          set({ activeTrace: status })
          if (status.finished && status.autoStop && !get().busy && !get().confirm) await stopMonitor()
        } else if (!get().busy) set({ activeTrace: undefined })
      } catch (e) {
        fail(e)
      } finally {
        waiting = false
      }
    }, 900)
    return () => window.clearInterval(timer)
  }, [active])
  return drag
}

type PageProps = { page: Page; animate: boolean }
function PageLayer({ page, animate }: PageProps) {
  const visible = useIsPresent()
  const Screen = page === 'library' ? Library : views[page]
  return (
    <motion.section
      className="page"
      data-page={page}
      tabIndex={-1}
      aria-labelledby={'nav-' + navPage(page)}
      inert={!visible}
      aria-hidden={!visible || undefined}
      initial={animate ? { opacity: 0 } : false}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: animate ? 0.15 : 0, ease: 'easeOut' }}
    >
      <Screen />
    </motion.section>
  )
}
function PageStack({ page, animate }: PageProps) {
  const active = navPage(page)
  const [route, setRoute] = useState<{ active: Page; previous?: Page }>({ active })
  if (active !== route.active) {
    setRoute({ active, previous: route.active })
    return null
  }
  // Each section owns its exit. When another shortcut interrupts a fade,
  // unmount older sections immediately instead of retaining a whole queue
  // of inert pages and their subscriptions. Reversing still reuses the key.
  return (
    <>
      {animate && route.previous && <AnimatePresence key={route.previous} />}
      <AnimatePresence key={active} initial={!!route.previous}>
        <PageLayer key={active} page={page} animate={animate} />
      </AnimatePresence>
    </>
  )
}
function Shell() {
  const page = useAZ((s) => s.page),
    gameLibrary = useAZ((s) => s.page === 'mods' && !s.manageMods),
    settings = useAZ((s) => s.settings)
  useTypography(settings)
  const drag = useShell()
  const dark = useDarkMode(settings.theme)
  const animate = useMotionEnabled()
  useLayoutEffect(() => {
    const root = document.documentElement
    root.classList.toggle('dark', dark)
    root.classList.toggle('compact', settings.compact)
    root.classList.toggle('motion-off', !settings.motion)
    root.dataset.accent = settings.themeAccent
  }, [settings.compact, settings.motion, settings.themeAccent, dark])
  useLayoutEffect(() => {
    // The snapshot callback may still have a synchronous React update pending.
    if (!animate) queueMicrotask(finishThemeChange)
  }, [animate])
  useEffect(() => {
    win?.setTheme(dark ? 'dark' : 'light').catch(() => {})
  }, [dark])
  return (
    <MotionConfig
      reducedMotion={animate ? 'never' : 'always'}
      transition={animate ? { duration: 0.2, ease: easing } : { duration: 0 }}
    >
      <Tooltip.Provider delayDuration={480} skipDelayDuration={80}>
        <div className="app-shell">
          <Sidebar drag={drag} dark={dark} />
          <main>
            <Titlebar dark={dark} />
            <motion.div
              className="page-area"
              initial={animate ? { opacity: 0.15 } : false}
              animate={{ opacity: 1 }}
              transition={{ duration: animate ? 0.32 : 0, ease: easing }}
            >
              <PageStack page={page} animate={animate} />
            </motion.div>
          </main>
        </div>
        <AnimatePresence>
          {drag && (
            <motion.div
              className="drag-cover"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
            >
              <motion.div
                initial={animate ? { scale: 0.88, y: 22 } : false}
                animate={{ scale: 1, y: 0 }}
                transition={animate ? spring : { duration: 0 }}
              >
                <DropArt active />
                <h2>{gameLibrary ? '松开以识别游戏或 ME3 配置' : '松开以识别所属软件'}</h2>
                <p>只读取文件信息，不会运行或移除文件</p>
              </motion.div>
            </motion.div>
          )}
        </AnimatePresence>
        <InspectDialogs />
        <PlanDialogs />
        <RegistrationDialog />
        <Overlays />
      </Tooltip.Provider>
    </MotionConfig>
  )
}
// Overlap the native reads with the first React render. The shell still
// handles any launch intent after the inventory is ready and listeners exist.
const initialInventory = boot()
createRoot(document.getElementById('root')!).render(<Shell />)
