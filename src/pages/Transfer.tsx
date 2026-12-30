import {
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { motion } from 'motion/react'
import {
  ArrowLeft,
  ArrowRight,
  ArchiveRestore,
  Archive,
  Check,
  ChevronRight,
  CircleCheckBig,
  Copy,
  FileKey2,
  Clapperboard,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  FolderSync,
  HardDrive,
  Info,
  KeyRound,
  MonitorCheck,
  PackageOpen,
  RefreshCw,
  ShieldCheck,
  X,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Glyph,
  Header,
  IconButton,
  Input,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
  easing,
  spring,
} from '@/components/common'
import { GameTransfer, omissions } from '@/components/GameTransfer'
import { Coverage, Report } from '@/components/TransferCoverage'
import { Relocate } from '@/components/Relocate'
import { RestoreLog } from '@/components/RestoreLog'
import { DataBrowser, FileNotes, NoteLines } from '@/components/TransferData'
import { ask, bump, copyText, fail, get, go, reveal, run, safe, set, toast, useAZ } from '@/lib/state'
import { pick } from '@/lib/api'
import { useMotionEnabled } from '@/lib/appearance'
import { bytes, cn, dateTime, kindText, sum } from '@/lib/utils'
import type { Outcome } from '@/lib/types'
import {
  toggleSet,
  baseName,
  canWrite,
  type Purpose,
  type Bundle,
  type Review,
  type Receipt,
  type Written,
  type Conflict,
} from '@/lib/transfer'
import './Transfer.css'

type Space = {
  volume: { root: string; free: number; fs: string; disks: number[]; maxFile: number; label: string }
  same: boolean | null
  binding: string
  estimated: number
  error: string
  folder: string
}
type Step = 'start' | 'choose' | 'files' | 'secure' | 'written' | 'review' | 'result'
type Tab = 'backup' | 'restore' | 'records' | 'move'
const purposeText = { portable: '重装系统或换机', local: '同机重装软件' }
const stepText: Record<Step, string> = {
  start: '用途',
  choose: '选择软件与额外资料',
  files: '勾选要带走的资料',
  secure: '确认备份范围',
  written: '备份结果',
  review: '核对恢复位置与差异',
  result: '恢复结果',
}
async function browse(kind: 'folder' | 'any', onPick: (p: string) => void) {
  try {
    const p = await pick(kind)
    if (p) onPick(p)
  } catch (e) {
    fail(e)
  }
}
function Illustration() {
  const animated = useMotionEnabled()
  const route = 'M62 65 C102 10 157 -4 167 70'
  return (
    <svg className="azt-art" viewBox="0 0 224 134" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="azt-b" x1="0" y1="0" x2="1" y2="1">
          <stop stopColor="var(--shade)" />
          <stop offset="1" stopColor="var(--action)" />
        </linearGradient>
        <linearGradient id="azt-f" x1="0" y1="0" x2="0" y2="1">
          <stop stopColor="#fff" />
          <stop offset="1" stopColor="#eaf0ff" />
        </linearGradient>
      </defs>
      <ellipse cx="110" cy="113" rx="95" ry="14" fill="var(--action)" opacity=".13" />
      <g transform="translate(9 28) rotate(-7 48 40)">
        <rect x="4" y="4" width="94" height="69" rx="11" fill="url(#azt-b)" />
        <rect x="10" y="10" width="82" height="55" rx="6" fill="url(#azt-f)" />
        <path d="M27 73h49l4 6c1 2 0 4-3 4H26c-3 0-4-2-3-4z" fill="var(--action)" />
        <path d="M27 27q0-4 4-4h13l6 5h21q4 0 4 4v17q0 4-4 4H31q-4 0-4-4Z" fill="#ffc36d" />
        <rect x="27" y="32" width="48" height="21" rx="4" fill="#ffd894" />
      </g>
      <path
        d={route}
        stroke="var(--brand)"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray="2 5"
        opacity=".68"
      />
      {animated && (
        <path
          className="azt-signal"
          d={route}
          pathLength="100"
          stroke="var(--aqua)"
          strokeWidth="4"
          strokeLinecap="round"
          strokeDasharray="7 100"
          strokeDashoffset="7"
        />
      )}
      <motion.g
        initial={animated ? { x: -48, y: 36, rotate: -20, scale: 0.55, opacity: 0 } : false}
        animate={{ x: 0, y: 0, rotate: 0, scale: 1, opacity: 1 }}
        transition={animated ? { ...spring, damping: 27, delay: 0.06 } : { duration: 0 }}
      >
        <g transform="translate(106 9)">
          <rect className="azt-sheet rear" width="36" height="45" rx="6" fill="var(--shade)" />
          <rect
            className="azt-sheet middle"
            width="36"
            height="45"
            rx="6"
            fill="var(--tint)"
            stroke="var(--shade)"
          />
          <g className="azt-sheet front">
            <rect width="36" height="45" rx="6" fill="url(#azt-f)" stroke="var(--shade)" />
            <path d="M9 15h18M9 22h12M9 29h15" stroke="var(--shade)" strokeWidth="3" strokeLinecap="round" />
          </g>
        </g>
      </motion.g>
      <g transform="translate(129 59)">
        <g className="azt-drive">
          <rect width="76" height="58" rx="13" fill="var(--action)" />
          <path d="M0 14Q0 0 14 0H62Q76 0 76 14V37Q76 44 69 44H7Q0 44 0 37Z" fill="url(#azt-b)" />
          <path d="M23 22v-5a8 8 0 0 1 16 0v5" stroke="#fff" strokeWidth="3" />
          <rect x="18" y="20" width="26" height="16" rx="4" fill="white" />
          <circle cx="61" cy="51" r="2.4" fill="#85f0cc" />
          <path d="M10 51h20" stroke="white" strokeWidth="2.4" strokeLinecap="round" />
        </g>
      </g>
    </svg>
  )
}
function Summary({ left, children }: { left: ReactNode; children: ReactNode }) {
  return (
    <div className="azt-foot">
      <div className="azt-total" role="status">
        {left}
      </div>
      {children}
    </div>
  )
}
function RecordLine({ row, open }: { row: Receipt; open: (v: string) => void }) {
  return (
    <div className="azt-row">
      <span className="small-mark">{row.local ? <HardDrive /> : <FileKey2 />}</span>
      <button className="azt-text" onClick={() => open(row.path)}>
        <span className="row gap-2">
          <strong className="ellipsis">{baseName(row.path)}</strong>
          <Pill tone={row.local ? 'warn' : 'brand'}>{row.local ? '仅原用户' : '独立包'}</Pill>
        </span>
        <span className="ellipsis" title={row.path}>
          {dateTime(row.time)} · {row.files ? row.files + ' 项 · ' + bytes(row.bytes) : '仅清单'} · {row.path}
        </span>
      </button>
      <IconButton label={'显示 ' + baseName(row.path)} onClick={() => reveal(row.path, true)}>
        <FolderOpen size={16} />
      </IconButton>
      <Button variant="outline" size="sm" onClick={() => open(row.path)}>
        打开
      </Button>
    </div>
  )
}
type Personal = { name: string; path: string; reason: string }
function Choose({
  selected,
  select,
  paths,
  change,
  move = false,
}: {
  move?: boolean
  selected: Set<string>
  select: (v: Set<string>) => void
  paths: string[]
  change: (v: string[]) => void
}) {
  const apps = useAZ((s) => s.apps)
  const [query, filter] = useState(''),
    [extra, show] = useState(false),
    [only, limit] = useState(false)
  const [folders, showFolders] = useState<Personal[]>(),
    [marked, mark] = useState(new Set<string>())
  async function personal() {
    const choices = await run<Personal[]>('查找当前用户的常用文件夹', { op: 'transferPersonal' }, false)
    if (choices) {
      mark(new Set())
      showFolders(choices)
    }
  }
  const term = useDeferredValue(query.trim().toLowerCase())
  const rows = useMemo(
    () =>
      apps.filter(
        (a) =>
          (!only || selected.has(a.id)) &&
          [a.name, a.publisher, a.version, a.location].some((s) => s.toLowerCase().includes(term)),
      ),
    [apps, only, selected, term],
  )
  const count = rows.filter((a) => selected.has(a.id)).length
  const add = (kind: 'folder' | 'any') =>
    browse(kind, (p) => {
      if (paths.some((path) => path.toLowerCase() === p.toLowerCase())) {
        toast('已添加过这个位置')
        return
      }
      change([...paths, p])
      show(true)
    })
  return (
    <>
      <div className="azt-pick">
        <SearchField hotkey value={query} onChange={filter} placeholder="搜索软件、发布者或位置" />
        {!!paths.length && (
          <Button variant="secondary" onClick={() => show(true)}>
            额外资料 · {paths.length}
          </Button>
        )}
        {!move && (
          <Menu
            items={[
              { label: '常用个人文件夹', icon: FolderOpen, run: personal },
              { label: '添加文件夹', icon: FolderPlus, run: () => add('folder') },
              { label: '添加文件', icon: FilePlus2, run: () => add('any') },
            ]}
          >
            <Button variant="outline">
              <FolderPlus />
              添加资料
            </Button>
          </Menu>
        )}
      </div>
      <div className="azt-bulk">
        <Checkbox
          checked={count ? (count === rows.length ? true : 'indeterminate') : false}
          aria-label="选择当前软件"
          disabled={!rows.length}
          onCheckedChange={() =>
            select(
              toggleSet(
                selected,
                rows.map((a) => a.id),
              ),
            )
          }
        />
        <span>当前 {rows.length} 款</span>
        <button className="inline-link" aria-pressed={only} onClick={() => limit(!only)}>
          {only ? '显示全部软件' : '只看已选'}
        </button>
        <div className="spacer" />
        <span className="muted ellipsis">{move ? '本次只检查兼容性' : '可另加存档、模板和个人文件夹'}</span>
      </div>
      {rows.length ? (
        <VirtualList
          className="azt-rows"
          height={64}
          items={rows}
          itemKey={(a) => a.id}
          reset={term + only}
          render={(a) => (
            <div className={cn('azt-row', selected.has(a.id) && 'is-picked')}>
              <Checkbox
                aria-label={'选择 ' + a.name}
                checked={selected.has(a.id)}
                onCheckedChange={() => select(toggleSet(selected, [a.id]))}
              />
              <Glyph app={a} size={31} />
              <button
                className="azt-text"
                aria-pressed={selected.has(a.id)}
                onClick={() => select(toggleSet(selected, [a.id]))}
              >
                <strong className="ellipsis">{a.name}</strong>
                <span className="ellipsis">
                  {move
                    ? a.location || '尚未找到安装位置'
                    : [a.publisher || '未知发布者', a.version, a.arch].filter(Boolean).join(' · ')}
                </span>
              </button>
              <Pill>{a.system || a.blocked ? (move ? '保护' : '仅清单') : kindText[a.kind]}</Pill>
            </div>
          )}
        />
      ) : (
        <Empty title="没有符合条件的软件" hint="可以添加其他资料，也可以清空筛选。" />
      )}
      {folders && (
        <Modal
          title="常用个人文件夹"
          subtitle="按当前 Windows 用户的实际位置查找"
          close={() => showFolders(undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => showFolders(undefined)}>
                取消
              </Button>
              <div className="spacer" />
              <Button
                disabled={!marked.size}
                onClick={() => {
                  change([...paths, ...marked])
                  showFolders(undefined)
                }}
              >
                添加所选位置 · {marked.size}
              </Button>
            </>
          }
        >
          <Note>
            只检查你勾选的文件夹，下一步还能逐个选文件。重装后可另存到独立目录，避免覆盖新用户的桌面和文档。
          </Note>
          {folders.map(({ name, path, reason }) => {
            const present = paths.some((v) => v.toLowerCase() === path.toLowerCase())
            return (
              <div key={name} className={cn('azt-row azt-personal', marked.has(path) && 'is-picked')}>
                <Checkbox
                  aria-label={'加入' + name}
                  disabled={!!reason || present}
                  checked={present || marked.has(path)}
                  onCheckedChange={() => mark(toggleSet(marked, [path]))}
                />
                <div className="azt-text">
                  <span className="row gap-2">
                    <strong>{name}</strong>
                    {present ? <Pill>已添加</Pill> : reason && <Pill>无法加入</Pill>}
                  </span>
                  <span className="ellipsis" title={path}>
                    {path}
                  </span>
                  {reason && !present && (
                    <span className="ellipsis" title={reason}>
                      {reason}
                    </span>
                  )}
                </div>
              </div>
            )
          })}
        </Modal>
      )}
      {extra && (
        <Modal
          title="额外资料"
          subtitle="只加入你指定的文件或目录"
          close={() => show(false)}
          footer={
            <>
              <Button variant="outline" onClick={() => add('folder')}>
                <FolderPlus />
                添加文件夹
              </Button>
              <Button variant="outline" onClick={() => add('any')}>
                <FilePlus2 />
                添加文件
              </Button>
              <div className="spacer" />
              <Button onClick={() => show(false)}>加入检查</Button>
            </>
          }
        >
          <Note>
            恢复时由你选择另存目录。不要添加含有密码或密钥的资料。安装包、脚本、链接和识别出的敏感文件会被跳过。
          </Note>
          {paths.map((p) => (
            <div key={p} className="azt-path">
              <span>{p}</span>
              <IconButton label={'移除 ' + p} onClick={() => change(paths.filter((x) => x !== p))}>
                <X size={16} />
              </IconButton>
            </div>
          ))}
        </Modal>
      )}
    </>
  )
}

export default function Transfer() {
  const animated = useMotionEnabled()
  const panel = useRef<HTMLDivElement>(null)
  const seed = useRef(get().transferSeed)
  const externalFile = useAZ((s) => s.transferFile)
  const [step, stage] = useState<Step>('start'),
    [tab, chooseTab] = useState<Tab>(seed.current?.move ? 'move' : 'backup'),
    [purpose, setPurpose] = useState<Purpose>('portable')
  const [apps, selectApps] = useState(new Set(seed.current?.move ? [] : seed.current?.ids)),
    [paths, setPaths] = useState<string[]>(seed.current?.paths ?? [])
  const [draft, setDraft] = useState<Bundle>(),
    [selected, select] = useState(new Set<string>()),
    [folder, setFolder] = useState('')
  const [space, storage] = useState<Space>(),
    [recheck, diskTick] = useState(0),
    [diskFailed, setDiskFailed] = useState(false)
  const [pass, type] = useState(''),
    [repeat, again] = useState(''),
    [file, chooseFile] = useState('')
  const [review, view] = useState<Review>(),
    [policy, changePolicy] = useState<Conflict>('keep')
  const [written, save] = useState<Written>(),
    [outcomes, results] = useState<Outcome[]>([]),
    [records, history] = useState<Receipt[]>([])
  const [explain, help] = useState(false)
  const secret = useRef('')
  const trial = !!review?.maps.trial
  const local = purpose === 'local'
  const pack = step === 'review' || step === 'result' ? review?.pack : draft
  const selectedFiles = useMemo(() => pack?.files.filter((f) => selected.has(f.id)) || [], [pack, selected])
  const missedSources = useMemo(() => {
    const failed = new Set(written?.failed)
    return failed.size && draft ? draft.files.filter((f) => failed.has(f.id)).map((f) => f.source) : []
  }, [draft, written])
  const totals = bytes(sum(selectedFiles, (f) => f.size))
  useEffect(() => {
    storage(undefined)
    setDiskFailed(false)
    if (step !== 'secure' || !draft || (!local && !folder)) return
    let active = true
    void safe<Space>({
      op: 'transferSpace',
      mode: purpose,
      id: draft.id,
      ids: [...selected],
      path: local ? '' : folder,
      flag: !selected.size,
    }).then((v) => {
      if (active) {
        storage(v)
        setDiskFailed(!v)
      }
    })
    return () => {
      active = false
    }
  }, [selected, step, draft, purpose, local, folder, recheck])
  const refreshRecords = async () => {
    const h = await safe<Receipt[]>({ op: 'transferHistory' })
    if (h) history(h.sort((a, b) => b.time - a.time))
  }
  useEffect(() => {
    set({ transferSeed: undefined })
    void refreshRecords()
    return () => {
      secret.current = ''
      void safe({ op: 'transferClear' })
    }
  }, [])
  function clear() {
    type('')
    again('')
    secret.current = ''
    select(new Set())
    setDraft(undefined)
    view(undefined)
    changePolicy('keep')
    results([])
    save(undefined)
    void safe({ op: 'transferClear' })
  }
  function home(next: Tab = 'backup', source = '') {
    clear()
    stage('start')
    chooseTab(next)
    chooseFile(source)
    void refreshRecords()
  }
  useEffect(() => {
    if (!externalFile || get().transferFile !== externalFile) return
    set({ transferFile: undefined })
    home('restore', externalFile)
  }, [externalFile])
  function begin(mode: Purpose) {
    setPurpose(mode)
    stage('choose')
  }
  function back() {
    if (step === 'files') stage('choose')
    else if (step === 'secure') {
      type('')
      again('')
      stage('files')
    } else if (step === 'result') void match()
    else if (step === 'review') home('restore', file)
    else if (step === 'written') home('records')
    else home()
  }
  async function scan() {
    const data = await run<Bundle>('检查选中软件的配置与资料', { op: 'transferList', ids: [...apps], paths })
    if (data) {
      setDraft(data)
      select(new Set())
      stage('files')
    }
  }
  async function write() {
    if (!draft || !space || space.error) return
    if (
      omissions(draft, selected).length &&
      !(await ask(
        '有 ME3 引用未选齐',
        '配置涉及未选择、缺失或需手动检查的资源。仍可备份已选择的资料，但还原后需要单独核对。',
        '仅备份所选',
      ))
    )
      return
    if (
      !selected.size &&
      !(await ask(
        '只保存软件清单？',
        '本次没有勾选文件、设置或存档。仅清单可用来核对软件名称与版本，无法恢复资料。',
        '仅保存清单',
      ))
    )
      return
    const data = await run<Written>('创建备份并重新打开校验', {
      op: 'transferWrite',
      mode: purpose,
      id: draft.id,
      extra: space.binding,
      ids: [...selected],
      query: local ? '' : pass,
      path: local ? '' : folder,
      flag: !selected.size,
    })
    if (data) {
      save(data)
      type('')
      again('')
      bump()
      stage('written')
    }
  }
  async function retryMissing() {
    if (!draft || !written) return
    const failed = new Set(written.failed)
    const sources = new Set(draft.files.filter((f) => failed.has(f.id)).map((f) => f.source.toLowerCase()))
    const data = await run<Bundle>('重新扫描未备份项', { op: 'transferList', ids: [...apps], paths })
    if (data) {
      const fresh = data.files.filter((f) => sources.has(f.source.toLowerCase())).map((f) => f.id)
      setDraft(data)
      select(new Set(fresh))
      stage('files')
      toast('重新识别到 ' + fresh.length + ' / ' + failed.size + ' 项，请再次核对。补备后请同时保留两个包。')
    }
  }
  async function open() {
    const data = await run<Review>('验证迁移包与目标位置', { op: 'transferOpen', path: file, query: pass })
    if (data) {
      set({ toast: undefined })
      secret.current = data.local ? '' : pass
      type('')
      changePolicy('keep')
      view(data)
      select(new Set())
      stage('review')
    }
  }
  async function match(name = '', path?: string, retry?: Set<string>) {
    if (!review) return
    if (name && path === undefined) {
      if (
        name === 'trial' &&
        !(await ask(
          '先试还原资料？',
          '请选择一个有足够空间的本地文件夹。轻卸会为本次演练创建独立子目录，偏好登记只写为 JSON 文件。试还原副本没有加密，请妥善保管。',
          '选择试还原位置',
        ))
      )
        return
      await browse('folder', (p) => void match(name, p))
      return
    }
    const data = await run<Review>('重新匹配软件并核对差异', { op: 'transferMap', id: review.id, name, path })
    if (data) {
      view(data)
      changePolicy('keep')
      const eligible = retry
        ? data.targets.filter((t) => retry.has(t.id) && canWrite(t, 'keep')).map((t) => t.id)
        : []
      select(new Set(eligible))
      stage('review')
      if (retry) toast('已重选 ' + eligible.length + ' 项，其余请检查冲突与匹配状态')
    }
  }
  function conflictMode(next: Conflict) {
    if (!review) return
    if (policy !== 'keep')
      select(
        new Set(review.targets.filter((t) => selected.has(t.id) && t.state !== 'conflict').map((t) => t.id)),
      )
    changePolicy(next)
  }
  const conflicts = review?.targets.filter((t) => t.state === 'conflict' && selected.has(t.id)).length ?? 0
  async function restore() {
    if (!review || !selected.size) return
    const saves = selectedFiles.filter((f) => f.kind === '游戏存档')
    if (
      saves.length &&
      !(await ask(
        '单独确认游戏存档',
        '选中了 ' +
          saves.length +
          ' 份存档。请先退出游戏，核对游戏账号和云同步进度。更新的本地进度请选另存副本。',
        '确认恢复存档',
      ))
    )
      return
    const replace = conflicts > 0 && policy === 'replace'
    const warning = replace
      ? '其中 ' + conflicts + ' 个现有文件将先保留为同目录下的 .azprev 副本，再由旧资料替换。'
      : conflicts
        ? '其中 ' + conflicts + ' 项将另存副本，保留现有文件。'
        : '不会替换现有文件。'
    if (
      !(await ask(
        trial ? '确认试还原？' : '确认恢复所选资料？',
        (trial ? '只在试还原目录中写入 ' : '将按预览位置写入 ') +
          selected.size +
          ' 项，共 ' +
          totals +
          '。' +
          warning +
          '请先退出相关软件，只恢复来源可信的配置。',
        replace ? '备份并替换' : '确认恢复',
        replace,
      ))
    )
      return
    const rows = await run<Outcome[]>('复查目标并恢复所选资料', {
      op: 'transferRestore',
      id: review.id,
      ids: [...selected],
      mode: policy,
      flag: !!saves.length,
      query: secret.current,
    })
    if (rows) {
      results(rows)
      bump()
      stage('result')
    }
  }
  const done = useMemo(() => new Set(outcomes.filter((o) => o.ok).map((o) => o.target)), [outcomes])
  const retry = new Set([...selected].filter((id) => !done.has(id)))
  const isLocalFile = file.toLowerCase().endsWith('.azlocal')
  const canWritePack =
    space &&
    !space.error &&
    (local || Boolean(folder && Array.from(pass.trim()).length >= 10 && pass === repeat))
  const selectedCount = apps.size + paths.length
  const fileTotals = (
    <span>
      已选 <b key={selected.size}>{selected.size}</b> 项 · {totals}
    </span>
  )
  const title =
    step === 'start'
      ? tab === 'move'
        ? '同机换盘 · 先验证副本，试用后再释放空间'
        : '旧机备份 · 新系统按需恢复 · 同机重装保护'
      : step === 'review' || step === 'result'
        ? stepText[step] + ' · ' + baseName(file)
        : purposeText[purpose] + '  /  ' + stepText[step]
  const stepNo =
    step === 'choose' ? 1 : step === 'files' ? 2 : step === 'secure' ? 3 : step === 'written' ? 4 : 0
  const previous = useRef(step)
  const returning =
    step === 'start' ||
    (step === 'choose' && previous.current === 'files') ||
    (step === 'files' && (previous.current === 'secure' || previous.current === 'written')) ||
    (step === 'review' && previous.current === 'result')
  useLayoutEffect(() => {
    if (previous.current === step) return
    previous.current = step
    // On replacing a step, resume Tab inside the new panel. A portal owns its own focus.
    if (
      document.activeElement === document.body &&
      !document.querySelector('[role="dialog"], [role="alertdialog"]')
    ) {
      panel.current?.focus({ preventScroll: true })
    }
  }, [step])
  return (
    <>
      <Header
        title="搬家与备份"
        subtitle={
          <span className="ellipsis" title={title}>
            {title}
          </span>
        }
        actions={
          <>
            {step === 'start' && (
              <IconButton label="视频收藏与收纳规则" onClick={() => go('videos', 'transfer')}>
                <Clapperboard size={17} />
              </IconButton>
            )}
            {step === 'start' ? (
              <IconButton label="迁移须知" onClick={() => help(true)}>
                <Info size={17} />
              </IconButton>
            ) : (
              <>
                {!!stepNo && (
                  <div
                    role="progressbar"
                    aria-label="备份步骤"
                    aria-valuemin={1}
                    aria-valuemax={4}
                    aria-valuenow={stepNo}
                    aria-valuetext={'第 ' + stepNo + ' 步，共 4 步 · ' + stepText[step]}
                    className="azt-steps"
                  >
                    <span aria-hidden="true">
                      <b key={stepNo}>{stepNo}</b> / 4
                    </span>
                    {[1, 2, 3, 4].map((n) => (
                      <i
                        key={n}
                        className={n <= stepNo ? 'active' : ''}
                        data-current={n === stepNo || undefined}
                      />
                    ))}
                  </div>
                )}
                {pack && ['review', 'result', 'files', 'secure'].includes(step) && (
                  <GameTransfer pack={pack} review={review} selected={selected} />
                )}
                {review && (step === 'review' || step === 'result') && <Report view={review} />}
                {review && (step === 'review' || step === 'result') && (
                  <RestoreLog view={review} refresh={() => match()} />
                )}
                {step === 'review' && (
                  <Button variant="outline" onClick={() => match()}>
                    <RefreshCw />
                    刷新匹配
                  </Button>
                )}
                <Button variant="ghost" onClick={back}>
                  <ArrowLeft />
                  {step === 'written' ? '备份记录' : step === 'review' ? '关闭包' : '返回'}
                </Button>
              </>
            )}
          </>
        }
      />
      <motion.div
        key={step}
        ref={panel}
        className="azt"
        role="region"
        aria-label={title}
        tabIndex={-1}
        initial={
          animated && previous.current !== step
            ? { opacity: 0.45, x: returning ? -14 : 14, scale: 0.994 }
            : false
        }
        animate={{ opacity: 1, x: 0, scale: 1 }}
        transition={{ duration: animated ? 0.23 : 0, ease: easing }}
      >
        {step === 'start' && (
          <>
            <div
              className="azt-tabs"
              onKeyDown={(event) => {
                if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
                const tabs = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button'))
                const i = tabs.indexOf(event.target as HTMLButtonElement)
                if (i < 0) return
                const target = {
                  ArrowLeft: (i + tabs.length - 1) % tabs.length,
                  ArrowRight: (i + 1) % tabs.length,
                  Home: 0,
                  End: tabs.length - 1,
                }[event.key]
                if (target === undefined) return
                event.preventDefault()
                tabs[target].focus()
              }}
            >
              <Tabs<Tab>
                value={tab}
                options={[
                  ['backup', '备份资料'],
                  ['restore', '恢复资料'],
                  ['move', '同机换盘'],
                  ['records', '备份记录', records.length],
                ]}
                change={(v) => {
                  type('')
                  chooseTab(v)
                }}
              />
            </div>
            {tab === 'move' && (
              <Relocate
                seed={seed.current?.move ? seed.current : undefined}
                renderPicker={(selected, select) => (
                  <Choose move selected={selected} select={select} paths={[]} change={() => {}} />
                )}
                backup={(ids) => {
                  selectApps(new Set(ids))
                  setPaths([])
                  chooseTab('backup')
                  begin('portable')
                }}
              />
            )}
            {tab === 'backup' && (
              <div className="azt-scroll">
                <button className="azt-hero" onClick={() => begin('portable')}>
                  <div className="azt-lead">
                    <span className="azt-tag">
                      <FileKey2 size={15} />
                      独立加密包 · .azpack
                    </span>
                    <h2>重装系统或换机</h2>
                    <p>
                      把软件清单、配置、个人资料和游戏存档带走。
                      <br />
                      在新系统自行安装软件后，再选择要恢复的内容。
                    </p>
                    <span className="azt-go">
                      开始备份{selectedCount ? ' · 已选 ' + selectedCount : ''}
                      <ArrowRight size={17} />
                    </span>
                  </div>
                  <Illustration />
                </button>
                <button className="azt-option" onClick={() => begin('local')}>
                  <span className="azt-tile">
                    <MonitorCheck size={22} />
                  </span>
                  <div>
                    <strong>同机重装软件</strong>
                    <p>仅限原 Windows 用户。重装系统、换账户或换机请选择独立加密包。</p>
                  </div>
                  <ChevronRight size={18} />
                </button>
                {records.length > 0 && (
                  <>
                    <div className="azt-heading">最近使用</div>
                    <RecordLine row={records[0]} open={(p) => home('restore', p)} />
                  </>
                )}
              </div>
            )}
            {tab === 'restore' && (
              <div className="azt-scroll">
                <div className="azt-form">
                  <div className="azt-form-title">
                    <span className="azt-tile">
                      <ArchiveRestore size={22} />
                    </span>
                    <div>
                      <h2>打开备份</h2>
                      <p>可以拖入一个备份包。确认恢复之前不会改动现有资料。</p>
                    </div>
                  </div>
                  <button
                    className="azt-picker"
                    onClick={() =>
                      browse('any', (p) => {
                        chooseFile(p)
                        type('')
                      })
                    }
                  >
                    <FolderOpen size={18} />
                    <span className="ellipsis" title={file}>
                      {file || '选择 .azpack 或 .azlocal 文件'}
                    </span>
                    <span>选择文件</span>
                  </button>
                  {isLocalFile ? (
                    <Note tone="warn">同机保护包需要使用原来的 Windows 账户打开。</Note>
                  ) : (
                    <label className="azt-label">
                      迁移包密码
                      <Input
                        aria-label="迁移包密码"
                        type="password"
                        autoComplete="off"
                        value={pass}
                        onChange={(e) => type(e.target.value)}
                        placeholder="创建备份时设置的独立密码"
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' && file && pass) void open()
                        }}
                      />
                    </label>
                  )}
                  <div className="azt-actions">
                    <Button disabled={!file || (!isLocalFile && !pass)} onClick={open}>
                      <ShieldCheck />
                      验证并打开
                    </Button>
                    <Button variant="ghost" onClick={() => chooseTab('records')}>
                      从记录选择
                    </Button>
                  </div>
                </div>
                <Note>
                  迁移包可离线使用。还没安装的软件会标为“等你安装”。可以先另存文档，安装后再重新核对配置。
                </Note>
              </div>
            )}
            {tab === 'records' &&
              (records.length ? (
                <>
                  <div className="azt-heading">按最近创建或验证时间排列 · 打开时再次校验原包</div>
                  <VirtualList
                    items={records}
                    itemKey={(r) => r.id}
                    height={72}
                    render={(r) => <RecordLine row={r} open={(p) => home('restore', p)} />}
                  />
                </>
              ) : (
                <Empty icon={Archive} title="还没有备份记录" hint="已有其他电脑的独立加密包，可以直接打开。">
                  <Button variant="outline" onClick={() => home('restore')}>
                    恢复资料
                  </Button>
                </Empty>
              ))}
          </>
        )}
        {step === 'choose' && (
          <>
            <Choose selected={apps} select={selectApps} paths={paths} change={setPaths} />
            <Summary
              left={
                <span>
                  已选 <b key={apps.size}>{apps.size}</b> 款软件 · {paths.length} 个额外位置
                </span>
              }
            >
              <Button disabled={!selectedCount} onClick={scan}>
                检查资料
                <ArrowRight />
              </Button>
            </Summary>
          </>
        )}
        {step === 'files' && draft && (
          <DataBrowser
            pack={draft}
            selected={selected}
            select={select}
            footer={
              <Summary left={fileTotals}>
                {selected.size > 0 && (
                  <Button variant="ghost" onClick={() => select(new Set())}>
                    清空
                  </Button>
                )}
                <Button onClick={() => stage('secure')}>
                  {selected.size ? '确认范围' : '仅导出清单'}
                  <ArrowRight />
                </Button>
              </Summary>
            }
          />
        )}

        {step === 'secure' && draft && (
          <>
            <div className="azt-scroll">
              <div className="azt-form">
                <div className="azt-form-title">
                  <span className="azt-tile">{local ? <HardDrive size={22} /> : <KeyRound size={22} />}</span>
                  <div>
                    <h2>{local ? '创建同机保护包' : '创建独立迁移包'}</h2>
                    <p>
                      {draft.apps.length} 个来源 ·{' '}
                      {selected.size
                        ? '备份 ' + selected.size + ' 项 · ' + totals
                        : '仅导出清单，不含文件或配置'}{' '}
                      · {draft.files.length - selected.size} 项未选
                    </p>
                  </div>
                  <FileNotes skipped={draft.skipped} notes={draft.notes} />
                </div>
                <Coverage pack={draft} selected={selected} />
                {draft.incomplete && (
                  <Note tone="warn">
                    系统软件清单未读全，无法核对所有共用者。本包只能试还原或另存，建议恢复访问后重新扫描备份。
                  </Note>
                )}
                {selectedFiles.some((f) => f.caution) && (
                  <Note tone="warn">
                    有 {selectedFiles.filter((f) => f.caution).length}{' '}
                    项配置含绝对路径、网络地址或启动命令。仍可备份，恢复时需先另存核对。
                  </Note>
                )}
                {local ? (
                  <Note tone="warn">
                    备份存放在本机轻卸数据目录，仅原 Windows 用户可解密。重装 Windows
                    或换电脑请返回选择“重装系统或换机”。
                  </Note>
                ) : (
                  <>
                    <button
                      className="azt-picker"
                      onClick={() =>
                        browse('folder', (p) => {
                          storage(undefined)
                          setFolder(p)
                          diskTick((n) => n + 1)
                        })
                      }
                    >
                      <FolderOpen size={18} />
                      <span className="ellipsis" title={folder}>
                        {folder || '请选择不会被重装清除的位置'}
                      </span>
                      <span>选择保存位置</span>
                    </button>
                    <div className="azt-pair">
                      <label className="azt-label">
                        设置独立密码
                        <Input
                          aria-label="设置独立密码"
                          type="password"
                          placeholder="至少 10 个字符"
                          value={pass}
                          onChange={(e) => type(e.target.value)}
                          autoComplete="new-password"
                        />
                      </label>
                      <label className="azt-label">
                        再次输入密码
                        <Input
                          aria-label="再次输入密码"
                          type="password"
                          value={repeat}
                          onChange={(e) => again(e.target.value)}
                          autoComplete="new-password"
                          aria-invalid={!!repeat && pass !== repeat}
                        />
                      </label>
                    </div>
                    {!!repeat && pass !== repeat && (
                      <div className="azt-warning" role="status">
                        两次输入的密码不一致
                      </div>
                    )}
                    <Note tone="warn">
                      密码遗失无法找回。请把密码另行保存，迁移包放在独立硬盘等安全位置。重装前在目标设备上打开一次，确认重要内容齐全。
                    </Note>
                  </>
                )}
                {(local || folder) && (
                  <div className="azt-disk" role="status" aria-busy={!space && !diskFailed}>
                    <div className="row gap-2">
                      <HardDrive size={17} />
                      <strong>
                        {space
                          ? [
                              space.volume.root,
                              space.volume.label,
                              space.volume.fs,
                              space.volume.disks.length
                                ? '磁盘 ' + space.volume.disks.join('、')
                                : '磁盘编号未知',
                            ]
                              .filter(Boolean)
                              .join(' · ')
                          : diskFailed
                            ? '无法检查目标盘'
                            : '正在核对磁盘…'}
                      </strong>
                      <span className="spacer" />
                      <IconButton label="重新核对磁盘" onClick={() => diskTick((n) => n + 1)}>
                        <RefreshCw size={15} />
                      </IconButton>
                    </div>
                    {space && (
                      <>
                        <p>
                          可用 {bytes(space.volume.free)} · 含临时写入预计需 {bytes(space.estimated)}
                          {space.volume.maxFile ? ' · 单文件须小于 4 GB' : ''}
                        </p>
                        {local && (
                          <p title={space.folder} className="ellipsis">
                            {space.folder}
                          </p>
                        )}
                        {space.error && <div className="azt-warning">{space.error}</div>}
                        {!local && (
                          <div className={space.same !== false ? 'azt-warning' : 'muted'}>
                            {space.same === true
                              ? '此位置与 Windows 在同一块磁盘上，换盘或格式化前请把包复制到别处。'
                              : space.same === null
                                ? '无法确认是否为独立硬盘，请自行核对存放位置。'
                                : '与系统盘的磁盘编号不同，请确认这块磁盘会被保留。'}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                )}
                {!!omissions(draft, selected).length && (
                  <Note tone="warn">
                    {omissions(draft, selected).length} 条 ME3
                    引用缺少资源或需要手动检查，请查看右上角的引用与路径。
                  </Note>
                )}
                <details>
                  <summary>查看备份明细 · {selected.size} 项</summary>
                  {Array.from(new Set(selectedFiles.map((f) => f.kind))).map((k) => (
                    <p key={k}>
                      {k} · {selectedFiles.filter((f) => f.kind === k).length} 项
                    </p>
                  ))}
                  <p>不会卸载软件或清除原件。敏感信息识别有局限，请自行核对配置与个人文件。</p>
                </details>
              </div>
            </div>
            <Summary left={fileTotals}>
              <Button disabled={!canWritePack} onClick={write}>
                <Archive />
                创建并校验
              </Button>
            </Summary>
          </>
        )}
        {step === 'written' && written && draft && (
          <>
            <div className="azt-scroll">
              <div className="azt-form">
                <div className="azt-form-title">
                  <span className="azt-tile good">
                    <CircleCheckBig size={24} />
                  </span>
                  <div>
                    <h2>{written.failed.length ? '部分资料已备份' : '备份包校验通过'}</h2>
                    <p>
                      {written.receipt.apps} 个来源 ·{' '}
                      {written.receipt.files
                        ? written.receipt.files + ' 项已验证 · ' + bytes(written.receipt.bytes)
                        : '仅软件清单'}{' '}
                      · {written.failed.length} 项未备份
                    </p>
                  </div>
                  <FileNotes notes={written.notes} skipped={written.receipt.skipped} />
                </div>
                <Coverage pack={draft} selected={selected} failed={written.failed} />
                {!local && space?.same !== false && (
                  <Note tone="warn">
                    {space?.same ? '备份仍和系统在同一块磁盘上。' : '还不能确认备份位置与系统盘相互独立。'}
                    请复制到重装不会清除的其他磁盘并在那里再次打开。
                  </Note>
                )}
                <div className="azt-path">
                  <span>{written.receipt.path}</span>
                  <IconButton label="复制备份路径" onClick={() => copyText(written.receipt.path)}>
                    <Copy size={16} />
                  </IconButton>
                  <IconButton label="打开备份位置" onClick={() => reveal(written.receipt.path, true)}>
                    <FolderOpen size={16} />
                  </IconButton>
                </div>
                <Note tone={local || !!written.failed.length || !written.receipt.files ? 'warn' : 'good'}>
                  {local
                    ? '同机保护包仅用于当前 Windows 用户。重装系统前请另外创建独立迁移包。'
                    : written.receipt.files
                      ? '将迁移包复制到新系统后，请用密码验证。先查看软件清单，再自行安装需要的软件。'
                      : '本包只有软件清单，不能用于恢复任何配置或存档。'}
                </Note>
                {written.failed.length > 0 && (
                  <>
                    <Note tone="warn">以下内容未备份。关闭占用软件后可单独补备，之前的包仍需保留。</Note>
                    <NoteLines notes={missedSources} />
                  </>
                )}
              </div>
            </div>
            <Summary left={<Pill tone="good">原件已保留</Pill>}>
              {written.failed.length > 0 && (
                <Button variant="outline" onClick={retryMissing}>
                  补备遗漏项
                </Button>
              )}
              <Button onClick={() => home('restore', written.receipt.path)}>
                <PackageOpen />
                检查恢复
              </Button>
            </Summary>
          </>
        )}
        {step === 'review' && review && (
          <DataBrowser
            pack={review.pack}
            review={review}
            selected={selected}
            select={select}
            policy={policy}
            changePolicy={conflictMode}
            remap={match}
            openList={outcomes.length === 0}
            footer={
              <Summary
                left={
                  <>
                    {fileTotals}
                    {conflicts > 0 && (
                      <Pill tone="warn">
                        {policy === 'replace' ? '替换 ' : '另存 '}
                        {conflicts} 项
                      </Pill>
                    )}
                  </>
                }
              >
                {trial ? (
                  <Button variant="ghost" onClick={() => match('*', '')}>
                    退出试还原
                  </Button>
                ) : (
                  <>
                    <Button
                      variant="ghost"
                      onClick={() => match('trial')}
                      disabled={!review.pack.files.length}
                    >
                      试还原
                    </Button>
                    <Button variant="ghost" onClick={() => match('*')}>
                      <FolderSync />
                      全部另存
                    </Button>
                  </>
                )}
                <Button disabled={!selected.size} onClick={restore}>
                  <ArchiveRestore />
                  {trial ? '试还原所选' : '恢复所选'}
                </Button>
              </Summary>
            }
          />
        )}
        {step === 'result' && review && (
          <>
            <div className="azt-status">
              <span className="azt-tile good">
                <Check size={22} />
              </span>
              <div>
                <h2>
                  {trial ? '试还原 · ' : ''}已核验 {done.size} / {selected.size} 项
                </h2>
                <p>
                  失败 {outcomes.length - done.size} 项 · 未执行 {selected.size - outcomes.length} 项 ·
                  迁移包已保留
                </p>
              </div>
            </div>
            {outcomes.length ? (
              <VirtualList
                items={outcomes}
                itemKey={(o) => o.target}
                height={68}
                render={(o) => (
                  <div className="azt-row">
                    <Pill tone={o.ok ? 'good' : 'warn'}>{o.ok ? '已核验' : '待处理'}</Pill>
                    <button className="azt-text" title={o.message} onClick={() => copyText(o.message)}>
                      <strong className="ellipsis">{o.name}</strong>
                      <span className="ellipsis">{o.message}</span>
                    </button>
                    <IconButton label={'复制结果 ' + o.name} onClick={() => copyText(o.message)}>
                      <Copy size={15} />
                    </IconButton>
                  </div>
                )}
              />
            ) : (
              <Empty title="已停止恢复" hint="可以重新核对并选择尚未处理的资料。" />
            )}
            <Summary
              left={
                <button className="inline-link" onClick={() => home('records')}>
                  关闭备份
                </button>
              }
            >
              {!!retry.size && (
                <Button variant="outline" onClick={() => match('', undefined, retry)}>
                  重试未完成项
                </Button>
              )}
              {trial ? (
                <Button onClick={() => match('*', '')}>退出试还原</Button>
              ) : (
                <Button onClick={() => match()}>继续核对</Button>
              )}
            </Summary>
          </>
        )}
      </motion.div>
      {explain && (
        <Modal
          title="迁移须知"
          close={() => help(false)}
          footer={<Button onClick={() => help(false)}>知道了</Button>}
        >
          <div className="azt-guide">
            <h3>重装系统前</h3>
            <p>
              先退出要备份的软件，选择独立加密包，检查存档、预设和个人资料。缺少的位置可手动补充。把迁移包放在重装不会影响的另一块硬盘上，并在新设备打开复核。
            </p>
            <h3>换电脑后</h3>
            <p>
              核对软件清单并自行安装。轻卸检查身份、版本和文件内容，默认保留已有文件。安装位置改变、身份不明或未安装时，可以先另存资料，等待稍后核对。
            </p>
            <h3>试还原和单个文件指定目录</h3>
            <p>
              打开包，进入资料列表。选择试还原，确认后仅写到独立子目录。退出试还原会恢复自动匹配，试还原文件保留。常用文档和存档可以在文件详情中单独指定位置。
            </p>
            <h3>覆盖范围</h3>
            <p>
              只处理选中的数据。不会搬走系统组件、驱动、程序安装包或整套注册表。密码、授权、云端资料请通过应用官方方式迁移。敏感内容筛查不能识别所有格式。
            </p>
            <h3>保护包的区别</h3>
            <p>
              .azpack 用独立密码，支持换机。.azlocal 依赖原 Windows
              账户。离开本页会关闭预览，不会自动写入资料。
            </p>
          </div>
        </Modal>
      )}
    </>
  )
}
