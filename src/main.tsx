import { Suspense, lazy, useEffect, useState, type ComponentType, type Ref } from 'react'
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
  prefs,
  browse,
  selectWindow,
  stopMonitor,
  ask,
} from './lib/state'
import type { Page, Trace } from './lib/types'
import { win, call } from './lib/api'
import { attachVideoTimer } from './lib/videoTimer'
import { attachVideoSearch, useVideoSearch } from './lib/videoSearch'
import { SearchSlot } from './components/VideoSearchSlot'
import { attachExitGuard } from './lib/exit'
import { useTypography } from './lib/typography'
import { listen } from '@tauri-apps/api/event'
import { receiveLaunch } from './lib/state'
import { Overlays, Menu, spring, IconButton, easing, Pill } from './components/common'
import { SidebarBrand } from './components/SidebarBrand'
import { DropArt } from './components/artwork'
import { navPage, sections } from './components/SectionHeader'
import { InspectDialogs } from './components/Inspect'
import { RegistrationDialog } from './components/Registration'
import { PlanDialogs } from './components/Plan'
import Library, { libraryFocus } from './pages/Library'
import Discovery from './pages/Discovery'
import Space from './pages/Space'
import Monitor from './pages/Monitor'
import Startup from './pages/Startup'
import Vault from './pages/Vault'
import HistoryPage from './pages/History'
import SettingsPage from './pages/Settings'
import './style.css'
import './tools.css'
import './pages/Games.css'

const Videos = lazy(() => import('./pages/Videos'))
const Transfer = lazy(() => import('./pages/Transfer'))
const Games = lazy(() => import('./pages/Games'))
const ReleaseNotes = lazy(() => import('./components/ReleaseNotes'))
const views: Record<Page, ComponentType> = {
  library: Library,
  transfer: Transfer,
  discover: Discovery,
  mods: Games,
  videos: Videos,
  space: Space,
  monitor: Monitor,
  startup: Startup,
  vault: Vault,
  history: HistoryPage,
  settings: SettingsPage,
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
      aria-current={page === id ? 'page' : undefined}
      className="nav-btn"
      onClick={() => go(id)}
      title={label}
    >
      {page === id && (
        <motion.div
          className="nav-active"
          layoutId={id === 'settings' ? undefined : 'current-nav'}
          aria-hidden="true"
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
            whileHover="up"
            whileTap={{ scale: 0.97 }}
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
  const info = useAZ((s) => s.info),
    watching = useAZ((s) => !!s.activeTrace)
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
      {watching && (
        <button className="live-indicator" onClick={() => go('monitor')}>
          <span className="live-dot" />
          正在跟踪
        </button>
      )}
      <div className="spacer" data-tauri-drag-region />
      <IconButton label="从运行窗口定位软件" onClick={selectWindow}>
        <MousePointer2 size={16} />
      </IconButton>
      <IconButton
        label={dark ? '切换浅色' : '切换深色'}
        onClick={() => prefs({ theme: dark ? 'light' : 'dark' })}
      >
        <AnimatePresence mode="wait" initial={false}>
          <motion.span
            key={String(dark)}
            initial={{ rotate: -65, scale: 0.6, opacity: 0 }}
            animate={{ rotate: 0, scale: 1, opacity: 1 }}
            exit={{ rotate: 65, scale: 0.6, opacity: 0 }}
            transition={{ duration: 0.13 }}
          >
            {dark ? <Sun size={17} /> : <Moon size={16} />}
          </motion.span>
        </AnimatePresence>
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
      <button className="win-btn close-win" aria-label="退出净空" onClick={() => win?.close().catch(fail)}>
        <X size={17} />
      </button>
    </div>
  )
}

function useShell() {
  const [drag, setDrag] = useState(false)
  useEffect(() => {
    boot().then(() => {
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
        go('settings')
      }
      if (e.ctrlKey && e.key.toLowerCase() === 'l') {
        e.preventDefault()
        selectWindow()
      }
      if (e.altKey && !e.ctrlKey && /^[0-9]$/.test(e.key)) {
        e.preventDefault()
        go(shortcuts[Number(e.key)])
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

function PageLayer({ ref, page, animate }: { ref?: Ref<HTMLElement>; page: Page; animate: boolean }) {
  const visible = useIsPresent()
  const Screen = views[page]
  return (
    <motion.section
      ref={ref}
      className="page"
      data-page={page}
      inert={!visible}
      aria-hidden={!visible || undefined}
      initial={{ opacity: 0, y: 9, filter: 'blur(3px)' }}
      animate={{ opacity: 1, y: 0, filter: 'blur(0px)' }}
      exit={{ opacity: 0, y: -5, filter: 'blur(1px)', pointerEvents: 'none' }}
      transition={{ duration: animate ? 0.22 : 0, ease: easing }}
    >
      <Suspense
        fallback={
          <div className="muted text-sm" role="status">
            正在打开…
          </div>
        }
      >
        <Screen />
      </Suspense>
    </motion.section>
  )
}
function Shell() {
  const page = useAZ((s) => s.page),
    gameLibrary = useAZ((s) => s.page === 'mods' && !s.manageMods),
    settings = useAZ((s) => s.settings)
  useTypography(settings)
  const drag = useShell()
  const [systemDark, systemTheme] = useState(matchMedia('(prefers-color-scheme: dark)').matches)
  useEffect(() => {
    const q = matchMedia('(prefers-color-scheme: dark)')
    const update = () => systemTheme(q.matches)
    q.addEventListener('change', update)
    return () => q.removeEventListener('change', update)
  }, [])
  const dark = settings.theme === 'dark' || (settings.theme === 'system' && systemDark)
  useEffect(() => {
    const root = document.documentElement
    root.classList.toggle('dark', dark)
    root.classList.toggle('compact', settings.compact)
    root.classList.toggle('motion-off', !settings.motion)
    root.dataset.accent = settings.themeAccent
    win?.setTheme(dark ? 'dark' : 'light').catch(() => {})
  }, [settings, dark])
  return (
    <MotionConfig
      reducedMotion={settings.motion ? 'user' : 'always'}
      transition={settings.motion ? { duration: 0.22, ease: easing } : { duration: 0 }}
    >
      <Tooltip.Provider delayDuration={480} skipDelayDuration={80}>
        <div className="app-shell">
          <Sidebar drag={drag} dark={dark} />
          <main>
            <Titlebar dark={dark} />
            <div className="page-area">
              <AnimatePresence mode="popLayout" initial={false}>
                <PageLayer key={navPage(page)} page={page} animate={settings.motion} />
              </AnimatePresence>
            </div>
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
              <motion.div initial={{ scale: 0.88, y: 22 }} animate={{ scale: 1, y: 0 }} transition={spring}>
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
createRoot(document.getElementById('root')!).render(<Shell />)
