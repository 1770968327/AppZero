import { ServicePanel } from '@/components/TraceService'
import { selectTheme, useMotionEnabled } from '@/lib/appearance'
import { useState, useEffect, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react'
import { motion } from 'motion/react'
import { FontBrowser } from '@/components/FontBrowser'
import {
  Search,
  RotateCcw,
  Minus,
  Plus,
  Check,
  FolderOpen,
  Keyboard,
  Monitor,
  Moon,
  Sun,
  Type,
} from 'lucide-react'
import {
  Button,
  Header,
  IconButton,
  Input,
  Modal,
  Note,
  Pill,
  Tabs,
  Toggle,
  logo,
  spring,
} from '@/components/common'
import { ask, bump, prefs, reveal, run, safe, useAZ, toast } from '@/lib/state'
import { cn } from '@/lib/utils'
import type { FontOption, Typeface } from '@/lib/types'
import oflCn from '@/fonts/OFL-975Yuan.txt?raw'
import { clampSize, choiceName, resetTypography } from '@/lib/typography'
import oflEn from '@/fonts/OFL-Nunito.txt?raw'
import './Settings.css'

// Both halves of the system preview show the same window, split along the seam.
function ThemeWindow({ dark = false }: { dark?: boolean }) {
  return (
    <span className="theme-scene" data-dark={dark || undefined}>
      <span className="theme-window">
        <span className="theme-rail">
          <img src={logo} alt="" draggable={false} />
          <i />
          <i />
        </span>
        <span className="theme-list">
          <i />
          <i />
          <i />
        </span>
      </span>
    </span>
  )
}

function moveChoice(event: KeyboardEvent<HTMLDivElement>) {
  if (event.altKey || event.ctrlKey || event.metaKey) return
  const choices = Array.from(event.currentTarget.querySelectorAll('button'))
  const current = choices.indexOf(event.target as HTMLButtonElement)
  if (current < 0) return
  const next = {
    ArrowLeft: (current + choices.length - 1) % choices.length,
    ArrowRight: (current + 1) % choices.length,
    Home: 0,
    End: choices.length - 1,
  }[event.key]
  if (next === undefined) return
  event.preventDefault()
  choices[next].focus()
}

function FontChoice() {
  const animate = useMotionEnabled()
  const settings = useAZ((s) => s.settings)
  const face = settings.typeface,
    size = clampSize(settings.fontSize)
  const [fonts, loaded] = useState<Typeface[]>()
  const [finding, find] = useState<'latin' | 'han'>()
  useEffect(() => {
    if (face !== 'custom' || fonts) return
    let dead = false
    safe<Typeface[]>({ op: 'fonts' }).then((result) => {
      if (!dead) loaded((result || []).sort((a, b) => a.name.localeCompare(b.name, 'zh-CN')))
    })
    return () => {
      dead = true
    }
  }, [face, fonts])
  const setSize = (n: number) => prefs({ fontSize: clampSize(n) })
  const caption = (f: FontOption) => (f === 'system' ? '系统默认' : f === 'round' ? '轻卸圆' : f.name)
  const chooser = (label: string, latin: boolean) => {
    const value = latin ? settings.fontLatin : settings.fontHan
    const values = fonts?.filter((v) => (latin ? v.latin : v.han)) || []
    const selected = choiceName(value)
    const choose = (id: string) => {
      const current = values.find((v) => v.name === id)
      const choice: FontOption =
        id === 'system' ? 'system' : current ? { name: current.name, full: current.full } : 'round'
      prefs(latin ? { fontLatin: choice } : { fontHan: choice })
    }
    return (
      <div className="type-select">
        <label htmlFor={latin ? 'az-western' : 'az-han'}>{label}</label>
        <div className="row gap-2">
          <select
            id={latin ? 'az-western' : 'az-han'}
            aria-label={label}
            value={selected}
            title={caption(value)}
            onChange={(e) => choose(e.target.value)}
          >
            <option value="round">轻卸圆</option>
            <option value="system">系统默认</option>
            {!fonts && <option disabled>正在读取本机字体…</option>}
            {selected !== 'system' && selected !== 'round' && !values.some((v) => v.name === selected) && (
              <option value={selected} disabled>
                {selected}
                {fonts ? ' · 不可用' : ''}
              </option>
            )}
            {values.map((v) => (
              <option key={v.name} value={v.name}>
                {v.name}
              </option>
            ))}
          </select>
          <IconButton
            label={latin ? '搜索英文与数字字体' : '搜索中文字体'}
            className="outlined"
            disabled={!values.length}
            onClick={() => find(latin ? 'latin' : 'han')}
          >
            <Search size={16} />
          </IconButton>
        </div>
      </div>
    )
  }
  const [open, show] = useState(false)
  const [compare, switchPreview] = useState<'current' | 'round'>('current')
  const actual = face !== 'round' && compare === 'current'
  const family =
    face === 'system'
      ? 'Windows 系统字体'
      : '中文 ' + caption(settings.fontHan) + '　英文与数字 ' + caption(settings.fontLatin)
  const [line, write] = useState('轻卸 · AppZero  软件管理与恢复')
  const [license, setLicense] = useState<'cn' | 'en'>()
  return (
    <>
      <Preference name="界面字体" hint="缺失的字符由系统字体补齐。">
        <div className="row gap-4">
          <button
            className="inline-link"
            aria-haspopup="dialog"
            onClick={() => {
              switchPreview('current')
              show(true)
            }}
          >
            预览字体
          </button>
          <Tabs
            mini
            value={face}
            change={(typeface) => prefs({ typeface })}
            options={[
              ['round', '轻卸圆'],
              ['system', '系统字体'],
              ['custom', '自定义'],
            ]}
          />
        </div>
      </Preference>
      {face === 'custom' && (
        <motion.div
          className="local-type"
          initial={animate ? { opacity: 0, y: -5 } : false}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: animate ? 0.16 : 0 }}
        >
          {chooser('中文字体', false)}
          {chooser('英文与数字', true)}
        </motion.div>
      )}
      {finding && fonts && (
        <FontBrowser
          fonts={fonts.filter((v) => (finding === 'latin' ? v.latin : v.han))}
          latin={finding === 'latin'}
          current={choiceName(finding === 'latin' ? settings.fontLatin : settings.fontHan)}
          close={() => find(undefined)}
          apply={({ name, full }) => {
            prefs(finding === 'latin' ? { fontLatin: { name, full } } : { fontHan: { name, full } })
            find(undefined)
          }}
        />
      )}
      <Preference name="界面字号" hint="12–18 px，标题和正文同步缩放。">
        <div className="row type-size">
          <IconButton label="减小字号" disabled={size <= 12} onClick={() => setSize(size - 1)}>
            <Minus size={15} />
          </IconButton>
          <input
            id="az-type-size"
            type="range"
            aria-label="界面字号"
            min="12"
            max="18"
            step="1"
            value={size}
            style={{ '--size-progress': ((size - 12) / 6) * 100 + '%' } as CSSProperties}
            onChange={(e) => setSize(e.target.valueAsNumber)}
            aria-valuetext={size + ' 像素'}
          />
          <IconButton label="增大字号" disabled={size >= 18} onClick={() => setSize(size + 1)}>
            <Plus size={15} />
          </IconButton>
          <output className="num" htmlFor="az-type-size">
            {size} px
          </output>
        </div>
      </Preference>
      <div className="type-example bar">
        <div className="min-w-0">
          <strong className="block ellipsis">软件管理 · AppZero</strong>
          <div className="muted ellipsis data-type">恢复存档　Profile01.me3　1.48 GB</div>
        </div>
        <Button size="sm" variant="ghost" onClick={resetTypography}>
          <RotateCcw />
          恢复默认字体
        </Button>
      </div>
      {open && (
        <Modal
          className="type-preview"
          title={
            <>
              <Type size={20} className="brand-text" />
              {license ? '字体授权' : actual ? '当前界面字体' : '轻卸圆 · AppZero Round'}
            </>
          }
          subtitle={
            license ? (
              'SIL Open Font License 1.1'
            ) : actual ? (
              <span className="block ellipsis" title={family}>
                {family}
              </span>
            ) : (
              '简体中文与拉丁字母 · 三档字重'
            )
          }
          close={() => {
            show(false)
            setLicense(undefined)
          }}
          footer={
            license ? (
              <Button variant="outline" onClick={() => setLicense(undefined)}>
                返回预览
              </Button>
            ) : (
              <>
                <div className="row gap-3 grow">
                  <button onClick={() => setLicense('cn')} className="inline-link">
                    中文字体授权
                  </button>
                  <button onClick={() => setLicense('en')} className="inline-link">
                    西文字体授权
                  </button>
                </div>
                <Button
                  onClick={() => {
                    if (!actual) prefs({ typeface: 'round' })
                    show(false)
                  }}
                >
                  {face === 'round' || actual ? '完成' : '使用轻卸圆'}
                </Button>
              </>
            )
          }
        >
          {license ? (
            <pre className="font-notice" tabIndex={0}>
              {license === 'cn' ? oflCn : oflEn}
            </pre>
          ) : (
            <>
              {face !== 'round' && (
                <div className="row mb-3">
                  <Tabs
                    mini
                    value={compare}
                    change={switchPreview}
                    options={[
                      ['current', '当前字体'],
                      ['round', '对比轻卸圆'],
                    ]}
                  />
                </div>
              )}
              <Input
                aria-label="试写一行文字"
                value={line}
                maxLength={100}
                onChange={(e) => write(e.target.value)}
                placeholder="试写一行文字"
              />
              <div
                key={compare}
                className="type-demo"
                style={actual ? { fontFamily: 'var(--ui)' } : undefined}
              >
                {(
                  [
                    ['粗体', 700],
                    ['中等', 500],
                    ['常规', 400],
                  ] as const
                ).map(([label, weight]) => (
                  <div key={weight}>
                    <small>
                      {label} {weight}
                    </small>
                    <span className="break" style={{ fontWeight: weight }}>
                      {line || '轻卸 · AppZero'}
                    </span>
                  </div>
                ))}
                <div>
                  <small>等宽数字</small>
                  <span className="num">0123456789 &nbsp; 1.48 GB</span>
                </div>
                <div>
                  <small>文件路径</small>
                  <span className="data-type">C:\Game\Profile01\MOD.me3</span>
                </div>
              </div>
              <p className="muted text-xs leading-relaxed">
                {actual
                  ? '系统会补齐缺失的字重和字符。下方授权仅适用于轻卸圆。'
                  : '基于霞鹜 975 圆体与 Nunito 改制，调整了中英文基线、数字 0 和大写 I。文件路径和版本号中启用带点的 0，以便与 O 区分。'}
              </p>
            </>
          )}
        </Modal>
      )}
    </>
  )
}

function Preference({ name, hint, children }: { name: string; hint?: string; children: ReactNode }) {
  return (
    <div className="setting-row">
      <div className="grow min-w-0">
        <strong>{name}</strong>
        {hint && <p className="break">{hint}</p>}
      </div>
      <div className="control">{children}</div>
    </div>
  )
}
type Integration = { enabled: boolean; repairable: boolean; partial: boolean; location: string }
function DesktopIntegration({ files = false }: { files?: boolean }) {
  const extra = files ? 'files' : ''
  const label = files ? '右键查文件归属' : '资源管理器右键菜单'
  const [status, update] = useState<Integration>()
  useEffect(() => {
    safe<Integration>({ op: 'integration', extra }).then(update)
  }, [])
  const change = async (flag: boolean) => {
    const repair = !!status?.repairable
    if (
      !(await ask(
        repair ? '修复轻卸菜单？' : flag ? '添加右键菜单？' : '移除右键菜单？',
        <>
          <p>
            {repair
              ? '更新旧版菜单名称，补齐缺失的入口，并将失效的路径指向当前程序。其他菜单保持原样。'
              : flag
                ? files
                  ? '仅为当前用户添加“用轻卸查文件归属”。查询不会运行文件。移动主程序前请先关闭此选项。'
                  : '仅为当前用户注册 EXE、MSI 和文件夹的右键入口，不添加开机启动项。请在移动程序前关闭此选项。'
                : '只移除由当前程序创建且内容一致的入口。'}
          </p>
          <div className="confirm-list">{status?.location}</div>
        </>,
        repair ? '确认修复' : flag ? '添加菜单' : '移除菜单',
      ))
    )
      return
    const result = await run<Integration>(
      '更新资源管理器菜单',
      { op: 'integration', mode: repair ? 'repair' : 'set', flag, extra },
      false,
    )
    if (result) {
      update(result)
      bump()
      toast(result.enabled ? '菜单已添加，Windows 11 中可能位于“显示更多选项”' : '菜单已移除')
    }
  }
  return (
    <Preference
      name={label}
      hint={
        status?.repairable
          ? '检测到旧版名称、缺失的菜单或失效的路径，可修复为当前版本。'
          : status?.partial
            ? '发现其他副本的菜单或不完整的登记，原内容受到保护。'
            : files
              ? '查任意本地文件的来源、使用者和打开方式。Windows 11 中可在“显示更多选项”查找。'
              : '从 EXE、MSI 跟踪安装，或从文件夹定位软件。关闭后不保留这些菜单。'
      }
    >
      {status?.repairable ? (
        <Button variant="outline" onClick={() => change(true)}>
          修复菜单
        </Button>
      ) : (
        <Toggle
          label={label}
          disabled={!status || status.partial}
          checked={!!status?.enabled}
          change={change}
        />
      )}
    </Preference>
  )
}
export default function SettingsPage() {
  const animate = useMotionEnabled()
  const info = useAZ((s) => s.info),
    s = useAZ((s) => s.settings)
  const [keys, show] = useState(false)
  const [models, listed] = useState<string[]>([])
  const detectModels = async () => {
    const found = await run<string[]>('读取本机模型列表', { op: 'models' }, false)
    if (!found) return
    listed(found)
    if (!found.length) {
      toast('未发现可用的本地离线模型', true)
      return
    }
    if (!s.model && found.length === 1) prefs({ model: found[0] })
    toast('已找到 ' + found.length + ' 个本地模型')
  }
  const themes = [
    ['light', '浅色', Sun],
    ['dark', '深色', Moon],
    ['system', '跟随系统', Monitor],
  ] as const
  const accents = [
    ['iris', '鸢尾紫', '#5752ea'],
    ['blue', '湖蓝', '#2378eb'],
    ['lake', '松石绿', '#098779'],
  ] as const
  const shortcuts = [
    ['聚焦搜索', 'Ctrl K / Ctrl F'],
    ['选择文件或快捷方式', 'Ctrl O'],
    ['从运行窗口定位', 'Ctrl L'],
    ['刷新软件清单', 'F5'],
    ['切换桌面与商店应用', 'Ctrl Tab'],
    ['软件列表、残留扫描、游戏与 MOD、空间分析', 'Alt 1 – 4'],
    ['安装跟踪、启动与后台', 'Alt 5 / 6'],
    ['恢复中心、操作时间线', 'Alt 7 / 8'],
    ['搬家与备份、视频管理', 'Alt 9 / 0'],
    ['打开偏好设置', 'Ctrl ,'],
    ['关闭弹窗或取消选择', 'Esc'],
  ]
  return (
    <>
      <Header
        title="偏好设置"
        subtitle="外观、软件清单和本地数据"
        actions={
          <Button variant="outline" aria-haspopup="dialog" onClick={() => show(true)}>
            <Keyboard />
            快捷键
          </Button>
        }
      />
      <div className="scroll-body settings-scroll">
        <section>
          <h3>外观与交互</h3>
          <div className="theme-choices" role="group" aria-label="主题" onKeyDown={moveChoice}>
            {themes.map(([id, name, Icon]) => (
              <motion.button
                className={cn('theme-card', s.theme === id && 'active')}
                aria-pressed={s.theme === id}
                onClick={(event) => selectTheme(id, event.currentTarget)}
                key={id}
                whileHover={animate ? { y: -2 } : undefined}
                whileTap={animate ? { scale: 0.98 } : undefined}
                transition={animate ? spring : { duration: 0 }}
              >
                <span className="theme-preview" aria-hidden="true">
                  <ThemeWindow dark={id === 'dark'} />
                  {id === 'system' && <ThemeWindow dark />}
                </span>
                <span className="row gap-2">
                  <Icon size={15} />
                  {name}
                  <span className="spacer" />
                  {s.theme === id && (
                    <span className="theme-selected">
                      <Check size={13} />
                    </span>
                  )}
                </span>
              </motion.button>
            ))}
          </div>
          <Preference name="强调色">
            <div className="row accent-options" role="group" aria-label="强调色" onKeyDown={moveChoice}>
              <span aria-hidden="true">{accents.find(([id]) => id === s.themeAccent)?.[1]}</span>
              {accents.map(([id, label, color]) => (
                <button
                  key={id}
                  title={label}
                  aria-label={label}
                  aria-pressed={s.themeAccent === id}
                  className="accent-choice"
                  style={{ background: color }}
                  onClick={() => prefs({ themeAccent: id })}
                >
                  {s.themeAccent === id && (
                    <motion.span
                      initial={animate ? { scale: 0.5 } : false}
                      animate={{ scale: 1 }}
                      transition={animate ? { ...spring, damping: 18 } : { duration: 0 }}
                    >
                      <Check size={15} />
                    </motion.span>
                  )}
                </button>
              ))}
            </div>
          </Preference>
          <FontChoice />
          <Preference
            name="界面动效"
            hint={
              s.motion && !animate
                ? 'Windows 已减少动态效果，仅保留游戏卡片的 3D 等交互。'
                : '页面切换、弹层和插画动效会尊重系统减弱动态效果设置。'
            }
          >
            <Toggle label="界面动效" checked={s.motion} change={(motion) => prefs({ motion })} />
          </Preference>
          <Preference name="紧凑列表" hint="减小行距，一屏显示更多软件。">
            <Toggle label="紧凑列表" checked={s.compact} change={(compact) => prefs({ compact })} />
          </Preference>
          <Preference name="最近安装" hint="包括所选天数内安装的软件和最近检测到的变化。">
            <select
              aria-label="最近安装范围"
              value={s.recent}
              onChange={(e) => prefs({ recent: Number(e.target.value) })}
            >
              {[3, 7, 14, 30, 90].map((n) => (
                <option key={n} value={n}>
                  最近 {n} 天
                </option>
              ))}
            </select>
          </Preference>
        </section>
        <section>
          <h3>本机 AI 辅助</h3>
          <Preference
            name="使用本机 Ollama 解释软件用途"
            hint="仅在主动读取模型或请求解释时连接 127.0.0.1:11434。解释只发送软件名称、发布者、版本、分类统计和保护标志，模型无权执行操作。"
          >
            <Toggle label="本机 AI" checked={s.ai} change={(ai) => prefs({ ai })} />
          </Preference>
          {s.ai && (
            <Preference name="本地模型名" hint="仅选择可信的离线模型。轻卸不会安装模型。">
              <div className="row gap-2 model-select">
                <Input
                  list="local-models"
                  aria-label="本地模型名"
                  className="model-input"
                  value={s.model}
                  placeholder="例如 qwen3:8b"
                  maxLength={129}
                  onChange={(e) => prefs({ model: e.target.value.trim() })}
                />
                <datalist id="local-models">
                  {models.map((name) => (
                    <option key={name} value={name} />
                  ))}
                </datalist>
                <Button size="sm" variant="outline" onClick={detectModels}>
                  读取模型
                </Button>
              </div>
            </Preference>
          )}
        </section>
        <section>
          <h3>本机数据与版本</h3>
          <DesktopIntegration />
          <DesktopIntegration files />
          <Preference name="可选组件" hint="按需安装、停用或卸载增强跟踪服务。无需组件即可备份和恢复。">
            <ServicePanel />
          </Preference>
          <Preference name="数据目录" hint={info?.data || '正在读取…'}>
            <Button variant="outline" size="sm" disabled={!info} onClick={() => info && reveal(info.data)}>
              <FolderOpen />
              打开目录
            </Button>
          </Preference>
          <Note>
            轻卸可免安装运行。记录和注册表备份由当前 Windows
            用户保护。文件备份和同盘隔离内容保留原文件格式，请勿删除或手动改动这些目录。
          </Note>
          <div className="row gap-3 mt-6">
            <img src={logo} alt="" width={32} />
            <strong>AppZero · 轻卸</strong>
            <Pill>v{info?.version || '—'} · x64</Pill>
            <div className="spacer" />
            <small className="muted">
              {info?.lab ? '隔离测试环境' : info?.admin ? '管理员权限' : '普通用户权限'}
            </small>
          </div>
        </section>
      </div>
      {keys && (
        <Modal
          className="settings-keys"
          title={
            <>
              <Keyboard size={20} className="brand-text" />
              快捷键
            </>
          }
          close={() => show(false)}
        >
          {shortcuts.map(([name, key]) => (
            <div key={key} className="key-row bar">
              {name}
              <kbd>{key}</kbd>
            </div>
          ))}
        </Modal>
      )}
    </>
  )
}
