import { createRoot } from 'react-dom/client'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { AnimatePresence, MotionConfig, motion, useReducedMotion } from 'motion/react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  ArrowRight,
  ArrowLeft,
  Check,
  ChevronRight,
  CircleAlert,
  Folder,
  HardDrive,
  Info,
  LoaderCircle,
  Minus,
  Moon,
  RefreshCw,
  ShieldCheck,
  Sun,
  Trash2,
  X,
} from 'lucide-react'
import mark from '../src/assets/appzero.svg'
import { Artwork } from './Artwork'
import {
  formatBytes,
  names,
  request,
  stages,
  steps,
  removingSteps,
  transact,
  type Action,
  type Settings,
} from './setup'
import './style.css'

type Phase = 'options' | 'working' | 'done'

function Option({
  label,
  onChange,
  value,
  blocked,
}: {
  label: string
  onChange: () => void
  value: boolean
  blocked: boolean
}) {
  return (
    <label className={'option' + (blocked ? ' disabled' : '')}>
      <input type="checkbox" checked={value} onChange={onChange} disabled={blocked} />
      <span className="tick">
        <Check size={14} strokeWidth={3} />
      </span>
      {label}
    </label>
  )
}

function ActionButton({
  children,
  disabled,
  click,
  secondary = false,
  danger = false,
}: {
  children: ReactNode
  disabled?: boolean
  click: () => void
  secondary?: boolean
  danger?: boolean
}) {
  return (
    <motion.button
      type="button"
      className={'button' + (secondary ? ' secondary' : '') + (danger ? ' danger' : '')}
      disabled={disabled}
      onClick={click}
      whileTap={disabled ? {} : { scale: 0.983 }}
      transition={{ duration: 0.12 }}
    >
      {children}
    </motion.button>
  )
}

function Details({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const element = dialog.current!
    element.showModal()
    return () => element.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      aria-labelledby="about"
      onCancel={onClose}
      onClick={(e) => {
        if (e.target === dialog.current) onClose()
      }}
    >
      <div className="about">
        <button className="icon dismiss" aria-label="关闭说明" onClick={onClose}>
          <X size={18} />
        </button>
        <h2 id="about">安装说明</h2>
        <p>
          只为当前 Windows
          账户安装。安装目录包含主程序、迁移指南、重装核对表和第三方授权说明。增强跟踪服务需另行安装。
        </p>
        <p>
          安装版和便携版共用当前账户的本地记录。桌面入口名为「AppZero
          净空（安装版）」，会保留原来的便携版快捷方式。
        </p>
        <p>
          可从 Windows
          的「已安装的应用」卸载，或再次运行本程序进行修复。卸载会保留个人备份、隔离文件和恢复记录。此预览版尚未签名。
        </p>
        <ActionButton click={onClose}>知道了</ActionButton>
      </div>
    </dialog>
  )
}

function App() {
  const [dark, setDark] = useState(() => matchMedia('(prefers-color-scheme: dark)').matches)
  const [phase, setPhase] = useState<Phase>('options')
  const [settings, setSettings] = useState<Settings | null>(null)
  const [action, setAction] = useState<Action>('install')
  const [index, setIndex] = useState(0)
  const [pending, setPending] = useState(false)
  const [customLocation, setCustomLocation] = useState(false)
  const [message, setMessage] = useState('')
  const [restart, setRestart] = useState(false)
  const [about, setAbout] = useState(false)
  const [notice, setNotice] = useState(false)
  const [choosingRemoval, setChoosingRemoval] = useState(false)
  const busy = useRef(false)
  const reduce = useReducedMotion()
  const s = settings
  const installed = Boolean(s?.previous)
  const removing = action === 'remove'
  const label = names[action]
  const mainRef = useRef<HTMLElement>(null)
  const mode = s?.operation ?? 'install'
  const status = phase === 'options' ? 0 : phase === 'working' ? 1 : 2
  const noSpace = s && s.free < s.bytes
  const warning = message || s?.issue || (!removing && noSpace ? '磁盘空间不足，请选择其他磁盘。' : '')
  const subheading =
    s?.previous && mode === 'update'
      ? 'v' + s.previous + ' → v' + s.version
      : 'v' + (s?.previous ?? s?.version ?? '')
  const closed = () => {
    if (busy.current) {
      setNotice(true)
      return
    }
    void getCurrentWindow().close()
  }

  async function refresh(kind: 'read_setup' | 'choose_folder' | 'inspect_folder' = 'read_setup') {
    if (busy.current) return
    busy.current = true
    setPending(true)
    setMessage('')
    try {
      const info = await request(kind)
      if (!info) return
      if (kind !== 'read_setup') setCustomLocation(kind === 'choose_folder')
      if (kind !== 'read_setup' && s) {
        info.menu = s.menu && !info.menuBlocked
        info.desktop = s.desktop && !info.desktopBlocked
      }
      setSettings(info)
      setAction(info.operation === 'newer' ? 'repair' : info.operation)
      setChoosingRemoval(false)
    } catch (e) {
      setMessage(String(e))
    } finally {
      busy.current = false
      setPending(false)
    }
  }

  useEffect(() => {
    let disposed = false
    const listener = listen<string>('setup-progress', ({ payload }) => {
      if (disposed) return
      if (payload === 'busy') {
        setNotice(true)
        return
      }
      setIndex((old) => Math.max(old, stages.indexOf(payload)))
    })
    void refresh()
    return () => {
      disposed = true
      void listener.then((unsub) => unsub())
    }
  }, [])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (about) return
      if (e.key === 'Escape') {
        if (choosingRemoval && phase === 'options') {
          back()
          return
        }
        closed()
      }
      if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && ['r', 'R'].includes(e.key))) e.preventDefault()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  useEffect(() => {
    if (mainRef.current) {
      mainRef.current.scrollTop = 0
      mainRef.current.focus({ preventScroll: true })
    }
  }, [phase, choosingRemoval])
  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
  }, [dark])
  function back() {
    setChoosingRemoval(false)
    setAction(mode === 'update' ? 'update' : 'repair')
    setMessage('')
  }
  async function apply() {
    if (!s || busy.current || s.issue || (!removing && noSpace)) return
    busy.current = true
    setNotice(false)
    setIndex(0)
    setPhase('working')
    setMessage('')
    try {
      const result = await transact(s, action)
      setRestart(result)
      setPhase('done')
    } catch (e) {
      setMessage(String(e))
      setPhase('options')
    } finally {
      busy.current = false
    }
  }
  async function launch() {
    if (busy.current) return
    busy.current = true
    setPending(true)
    try {
      await invoke('start_installed')
      await getCurrentWindow().close()
    } catch (e) {
      setMessage(String(e))
    } finally {
      busy.current = false
      setPending(false)
    }
  }

  const heading = removing
    ? '卸载净空'
    : mode === 'newer'
      ? '已安装更新的版本'
      : mode === 'repair'
        ? '管理净空'
        : mode === 'update'
          ? '更新净空'
          : '安装净空'
  const disabled = !!s?.issue || pending || (!removing && !!noSpace)
  const current = phase === 'working'
  return (
    <div className="setup">
      <aside className="branding">
        <div className="brand" data-tauri-drag-region="">
          <img src={mark} alt="" draggable={false} />
          <strong>AppZero</strong>
          <span>净空</span>
        </div>
        <Artwork phase={phase} removing={removing} />
        <ol className="steps" aria-label="操作进度">
          {[installed ? '管理' : '选项', label, '完成'].map((name, i) => (
            <li
              key={i}
              className={status >= i ? 'reached' : ''}
              aria-current={status === i ? 'step' : undefined}
            >
              <span>{status > i || phase === 'done' ? <Check size={13} strokeWidth={3} /> : i + 1}</span>
              {name}
            </li>
          ))}
        </ol>
      </aside>
      <header className="titlebar" data-tauri-drag-region="">
        <button
          className="icon"
          aria-label={dark ? '切换浅色' : '切换深色'}
          title={dark ? '切换浅色' : '切换深色'}
          onClick={() => setDark(!dark)}
        >
          {dark ? <Sun size={16} /> : <Moon size={16} />}
        </button>
        <div className="separator" />
        <button className="icon" aria-label="最小化" onClick={() => void getCurrentWindow().minimize()}>
          <Minus size={17} />
        </button>
        <button className="icon close" aria-label="关闭" onClick={closed}>
          <X size={17} />
        </button>
      </header>
      <main tabIndex={-1} ref={mainRef} aria-busy={current}>
        <AnimatePresence mode="wait" initial={false}>
          <motion.section
            key={phase + (removing ? 'remove' : '')}
            initial={reduce ? false : { opacity: 0, x: 9 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: reduce ? 0 : -6 }}
            transition={{ duration: reduce ? 0 : 0.16 }}
          >
            {!s ? (
              <div className="center" role="status">
                {message ? (
                  <>
                    <h1>无法读取安装信息</h1>
                    <p>{message}</p>
                    <ActionButton click={() => void refresh()}>重新检查</ActionButton>
                  </>
                ) : (
                  <>
                    <LoaderCircle className="spinner" />
                    正在检查安装状态…
                  </>
                )}
              </div>
            ) : phase === 'options' ? (
              <>
                <div className="heading">
                  <h1>{heading}</h1>
                  <div className="version">
                    {subheading}
                    <b />
                    Windows x64<span>{s.lab ? '隔离演练' : '预览版'}</span>
                  </div>
                </div>
                {removing ? (
                  <div className="summary">
                    <p>将移除安装版的程序文件和快捷方式。备份、隔离文件、恢复记录和独立跟踪服务都会保留。</p>
                    <p>如已开启资源管理器右键菜单，请先在净空中关闭，再退出净空。</p>
                    <div className="location">
                      <Folder size={18} />
                      <span>{s.folder}</span>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="destination">
                      <div className="field-title">
                        <label htmlFor="location">安装位置</label>
                        {!installed && customLocation && (
                          <button
                            className="text-action restore"
                            disabled={pending}
                            onClick={() => void refresh('inspect_folder')}
                            title="重置为默认安装目录"
                          >
                            恢复默认
                          </button>
                        )}
                      </div>
                      <div className={'field' + (s.issue ? ' invalid' : '')}>
                        <Folder size={18} />
                        <input
                          id="location"
                          aria-label="安装位置"
                          readOnly
                          value={s.folder}
                          title={s.folder}
                          onFocus={(e) => e.target.select()}
                        />
                        {!installed && (
                          <button
                            className="text-action browse"
                            disabled={pending}
                            onClick={() => void refresh('choose_folder')}
                          >
                            更改
                            <ChevronRight size={15} />
                          </button>
                        )}
                      </div>
                      <div className="disk">
                        <HardDrive size={15} />
                        {mode === 'newer' ? (
                          '当前版本已更新，请使用新版安装程序'
                        ) : (
                          <>
                            需要 {formatBytes(s.bytes)}
                            <b />
                            可用 {formatBytes(s.free)}
                          </>
                        )}
                      </div>
                    </div>
                    {mode === 'repair' || mode === 'newer' ? (
                      <p className="maintenance">
                        {mode === 'repair'
                          ? '修复会重新写入程序文件，恢复已选的快捷方式，并保留备份和配置。请先退出净空。'
                          : '本安装包为 v' + s.version + '，无法降级安装。'}
                      </p>
                    ) : (
                      <div className="options">
                        <Option
                          label="创建桌面快捷方式"
                          blocked={s.desktopBlocked || pending}
                          value={s.desktop}
                          onChange={() => setSettings({ ...s, desktop: !s.desktop })}
                        />
                        <Option
                          label="添加到开始菜单"
                          blocked={s.menuBlocked || pending}
                          value={s.menu}
                          onChange={() => setSettings({ ...s, menu: !s.menu })}
                        />
                      </div>
                    )}
                    {(s.desktopBlocked || s.menuBlocked) && !s.issue && (
                      <div className="hint">已跳过同名或不可用的快捷方式。</div>
                    )}
                  </>
                )}
                {warning && (
                  <div className="alert" role="alert">
                    <CircleAlert size={16} />
                    <span>{warning}</span>
                    {message && (
                      <button className="text-action" onClick={() => void refresh()}>
                        <RefreshCw size={14} />
                        刷新
                      </button>
                    )}
                  </div>
                )}
                <div className="bottom">
                  <div className="actions">
                    {removing ? (
                      <ActionButton click={back} secondary>
                        <ArrowLeft size={16} />
                        返回
                      </ActionButton>
                    ) : (
                      installed && (
                        <ActionButton
                          secondary
                          click={() => {
                            setMessage('')
                            setChoosingRemoval(true)
                            setAction('remove')
                          }}
                        >
                          <Trash2 size={16} />
                          卸载
                        </ActionButton>
                      )
                    )}
                    {mode === 'newer' && !removing ? (
                      <ActionButton click={closed}>关闭</ActionButton>
                    ) : (
                      <ActionButton click={() => void apply()} danger={removing} disabled={disabled}>
                        {pending ? <LoaderCircle size={18} className="spinner" /> : null}
                        {removing ? '确认卸载' : mode === 'repair' ? '修复安装' : '立即' + label}
                        {!removing && <ArrowRight size={18} />}
                      </ActionButton>
                    )}
                  </div>
                  <button className="detail-link" onClick={() => setAbout(true)}>
                    <ShieldCheck size={15} />
                    {removing ? '仅移除安装版' : '仅为当前用户安装'}
                    <b />
                    安装说明
                    <Info size={13} />
                  </button>
                </div>
              </>
            ) : current ? (
              <div className="center working" role="status">
                <h1>正在{label}净空</h1>
                <div className="progress-text">
                  <span>{(removing ? removingSteps : steps)[index]}</span>
                  <span>
                    {index + 1} / {steps.length}
                  </span>
                </div>
                <div
                  className="progress"
                  role="progressbar"
                  aria-label={label + '进度'}
                  aria-valuemin={0}
                  aria-valuemax={steps.length}
                  aria-valuenow={index + 1}
                >
                  <motion.div
                    initial={{ scaleX: 0.03 }}
                    animate={{ scaleX: (index + 1) / steps.length }}
                    transition={{ duration: reduce ? 0 : 0.45, ease: 'easeOut' }}
                  />
                </div>
                <p>{notice ? '操作完成后即可关闭安装程序。' : '请稍候，完成前请勿关闭电脑。'}</p>
              </div>
            ) : (
              <div className="center done" role="status">
                <div className="success">
                  <Check size={24} strokeWidth={2.6} />
                </div>
                <h1>{label}完成</h1>
                <p>
                  {restart
                    ? '请保存工作并重启 Windows，以完成更改。'
                    : removing
                      ? '已移除净空安装版，备份和恢复记录均已保留。'
                      : '已校验 AppZero ' + s.version + ' 的程序文件。'}
                </p>
                {!removing && (
                  <div className="location">
                    <Folder size={18} />
                    <span>{s.folder}</span>
                  </div>
                )}
                {message && (
                  <div className="alert" role="alert">
                    {message}
                  </div>
                )}
                <div className="actions">
                  {removing || restart ? (
                    <ActionButton click={closed}>完成</ActionButton>
                  ) : (
                    <>
                      <ActionButton secondary click={closed}>
                        关闭
                      </ActionButton>
                      <ActionButton disabled={pending} click={() => void launch()}>
                        启动净空
                        <ArrowRight size={18} />
                      </ActionButton>
                    </>
                  )}
                </div>
              </div>
            )}
          </motion.section>
        </AnimatePresence>
      </main>
      {about && <Details onClose={() => setAbout(false)} />}
    </div>
  )
}

createRoot(document.getElementById('root')!).render(
  <MotionConfig reducedMotion="user">
    <App />
  </MotionConfig>,
)
