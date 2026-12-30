import { useState } from 'react'
import { AnimatePresence } from 'motion/react'
import {
  ArrowRight,
  ArrowLeft,
  Box,
  ChevronDown,
  ChevronRight,
  Copy,
  FolderOpen,
  FolderSearch,
  Gamepad2,
  GitFork,
  Lock,
  Package,
  ScanSearch,
  ShieldCheck,
  ShieldPlus,
  TriangleAlert,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Header,
  IconButton,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
} from '@/components/common'
import { OrbitArt } from '@/components/artwork'
import {
  ask,
  browse,
  bump,
  beginTransfer,
  fail,
  get,
  go,
  reveal,
  run,
  safe,
  set,
  showProfiles,
  toast,
  useAZ,
} from '@/lib/state'
import { pick } from '@/lib/api'
import { cn, leaf, matches, searchTerms } from '@/lib/utils'
import { gameName, profilesFor, type Game } from '@/lib/games'
import type { Profile, Discovery } from '@/lib/types'
import { ClueList } from './Discovery'

type Resource = Profile['mods'][number]
function Details({ p }: { p: Profile }) {
  const [chosen, choose] = useState<string[]>([]),
    [query, search] = useState(''),
    [owners, display] = useState<Resource>(),
    [saved, save] = useState(false)
  const [result, done] = useState('')
  const selected = p.mods.filter((m) => chosen.includes(m.id))
  const toggle = (id: string) => choose((s) => (s.includes(id) ? s.filter((k) => k !== id) : [...s, id]))
  const backup = async () => {
    if (
      !(await ask(
        '备份已识别的存档？',
        <>
          <p>请先退出游戏。仅复制以下存档，原件留在原位置。</p>
          <div className="confirm-list">
            {p.saves.map((f) => (
              <div key={f}>{f}</div>
            ))}
          </div>
        </>,
        '备份存档',
      ))
    )
      return
    const count = await run<number>('正在校验存档备份', { op: 'modBackup', id: p.id })
    if (count) {
      bump()
      toast(`已备份 ${count} 份存档，可在恢复中心查看`)
      save(false)
    }
  }
  const write = async () => {
    if (
      !(await ask(
        '生成测试配置？',
        <>
          <p>将为 {p.name} 创建同目录副本，仅在副本中停用以下 MOD。其他配置、原始文件和存档都会保留。</p>
          <div className="confirm-list">
            {selected.map((m) => (
              <p key={m.id}>
                {m.name}
                {m.owners.length ? ' · 另有 ' + m.owners.length + ' 个配置使用' : ''}
              </p>
            ))}
          </div>
          <p>副本沿用原存档设置。运行游戏前请先备份，切回原配置即可恢复原有加载清单。</p>
        </>,
        '创建副本',
      ))
    )
      return
    const path = await run<string>('核对配置与共享引用', { op: 'modCopy', id: p.id, ids: chosen }, false)
    if (path) {
      bump()
      done(path)
      choose([])
    }
  }
  const terms = searchTerms(query)
  const shown = terms.length
    ? p.mods.filter((m) => matches(terms, m.name, m.path, m.owners.join(' ')))
    : p.mods
  return (
    <div className="mod-panel">
      <div className="row gap-3">
        <div className="grow min-w-0">
          <div className="row gap-2">
            <h3 className="ellipsis">{p.name}</h3>
            <Pill>{p.version || '未知'}</Pill>
            <Pill tone="brand">{p.game || '未指定游戏'}</Pill>
          </div>
          <p className="muted text-xs mt-1 ellipsis" title={p.path}>
            {p.path}
          </p>
        </div>
        <IconButton label="定位配置文件" onClick={() => reveal(p.path, true)}>
          <FolderOpen size={17} />
        </IconButton>
      </div>
      {p.error ? (
        <Note tone="err" className="mt-4">
          {p.error} · 保留原始配置
        </Note>
      ) : (
        <>
          <button className="save-banner row gap-2" onClick={() => save(true)}>
            <ShieldCheck size={19} />
            <strong>存档保护</strong>
            <span className="ellipsis">
              {p.save || '游戏默认存档'}
              {p.saves.length ? ' · 找到 ' + p.saves.length + ' 份' : ''}
            </span>
            <span className="spacer" />
            <span>{p.saves.length ? '备份存档' : '查看说明'}</span>
            <ChevronRight size={15} />
          </button>
          {p.blocked && <Note tone="warn">{p.blocked}</Note>}
          <div className="bar compact-toolbar">
            <strong className="text-sm">加载项 · {p.mods.length}</strong>
            <SearchField value={query} onChange={search} placeholder="搜索 MOD 或路径" hotkey />
          </div>
          {shown.length ? (
            <VirtualList
              height={70}
              items={shown}
              itemKey={(m) => m.id}
              reset={query}
              render={(m) => (
                <div className={cn('tool-row', chosen.includes(m.id) && 'is-picked')}>
                  <Checkbox
                    aria-label={'在副本停用 ' + m.name}
                    checked={chosen.includes(m.id)}
                    onCheckedChange={() => toggle(m.id)}
                    disabled={!!p.blocked}
                  />
                  <button
                    className="text-left min-w-0 grow"
                    onClick={() => toggle(m.id)}
                    title={m.path}
                    disabled={!!p.blocked}
                  >
                    <div className="row gap-1.5">
                      <strong className="ellipsis">{m.name}</strong>
                      <Pill>{m.kind === 'natives' ? '原生插件' : '资源包'}</Pill>
                      {!m.present && <Pill tone="warn">缺失</Pill>}
                    </div>
                    <p className="ellipsis">{m.path}</p>
                  </button>
                  {m.owners.length ? (
                    <button className="inline-link" onClick={() => display(m)}>
                      <GitFork size={15} />
                      {m.owners.length + 1} 份配置共用
                    </button>
                  ) : (
                    <small className="muted">未见共用</small>
                  )}
                  <IconButton label="查看资源位置" onClick={() => reveal(m.path, true)} disabled={!m.present}>
                    <FolderOpen size={16} />
                  </IconButton>
                </div>
              )}
            />
          ) : (
            <Empty icon={Package} title={query ? '没有符合条件的加载项' : '未指定资源包或原生插件'} />
          )}
          <div className="bar action-line" data-has-selection={chosen.length > 0 || undefined}>
            <small className="muted" role="status">
              只在副本中停用 {chosen.length} 项
            </small>
            <Button disabled={!chosen.length || !!p.blocked} onClick={write}>
              <Copy />
              生成测试配置
            </Button>
          </div>
        </>
      )}
      <AnimatePresence>
        {owners && (
          <Modal key="shared" title="共享资源引用" close={() => display(undefined)}>
            <Note tone="warn">
              以下配置指向同一个文件或文件夹。直接移动资源会同时影响它们。这里只列出已加载且能解析的配置。
            </Note>
            <div className="path-list">
              {[p.path, ...owners.owners].map((path) => (
                <p key={path} className="break">
                  <b>{leaf(path)}</b>
                  <br />
                  {path}
                </p>
              ))}
            </div>
          </Modal>
        )}
        {saved && (
          <Modal
            key="save"
            title="游戏存档保护"
            close={() => save(false)}
            footer={
              <>
                <Button variant="ghost" onClick={() => go('vault')}>
                  恢复中心
                </Button>
                <Button disabled={!p.saves.length} onClick={backup}>
                  <ShieldPlus />
                  备份存档
                </Button>
              </>
            }
          >
            <Note tone={p.warning ? 'warn' : 'good'}>
              {p.warning || '仅对已定位的独立存档生成备份。请在游戏退出后操作。'}
            </Note>
            <div className="path-list">
              {p.saves.map((s) => (
                <p key={s} className="break">
                  {s}
                </p>
              ))}
            </div>
            <p className="mt-3 text-xs muted">
              生成测试配置不会打开游戏。请先确认副本所用存档适合当前 MOD 组合。
            </p>
          </Modal>
        )}
        {result && (
          <Modal
            key="result"
            title="测试配置已生成"
            close={() => done('')}
            footer={
              <>
                <Button variant="outline" onClick={() => reveal(result, true)}>
                  <FolderOpen />
                  定位副本
                </Button>
                <Button
                  onClick={() => {
                    done('')
                    showProfiles([result, ...get().profileFiles])
                  }}
                >
                  检查新配置
                  <ArrowRight />
                </Button>
              </>
            }
          >
            <Note tone="good">副本已通过解析校验，源配置与存档未改动。</Note>
            <p className="break mt-3">{result}</p>
          </Modal>
        )}
      </AnimatePresence>
    </div>
  )
}

export default function Mods({ game: scope }: { game?: Game }) {
  const all = useAZ((s) => s.profiles),
    id = useAZ((s) => s.selectedProfile),
    found = useAZ((s) => s.gameScan || s.scan)
  const showAll = () => set({ manageMods: 'all' })
  const profiles = scope ? profilesFor(scope, all) : all
  const [tab, change] = useState<'profiles' | 'clues'>('profiles')
  type Known = { id: string; path: string; count: number; present: boolean }
  const [known, remembered] = useState<Known[]>()
  const seeKnown = async () => {
    const list = await safe<Known[]>({ op: 'knownProfiles' })
    if (list) remembered(list)
  }
  const forget = async (entry: Known) => {
    if (
      !(await ask(
        '忘记这份配置的本机引用记录？',
        <>
          <p>
            今后将无法使用这份缓存判断离线资源的归属，配置与 MOD
            文件会保留。默认目录和重新加载的配置仍会参与检查。
          </p>
          <p className="confirm-list">{entry.path}</p>
        </>,
        '忘记记录',
      ))
    )
      return
    const removed = await safe<string>({ op: 'forgetProfile', id: entry.id })
    if (removed) {
      set({
        profiles: all.filter((p) => p.path !== removed),
        profileFiles: get().profileFiles.filter((v) => v !== removed),
        measured: undefined,
      })
      bump()
      await seeKnown()
    }
  }
  const [q, query] = useState('')
  const terms = searchTerms(q)
  const clues = found?.clues.filter((c) => c.group === 'mod') || []
  const [carry, carryProfiles] = useState<string[]>()
  const sources = profiles.filter((p) => carry?.includes(p.id))
  const fullPaths = Array.from(
    new Set(
      sources.flatMap((p) => [p.path, ...p.saves, ...p.mods.filter((m) => m.present).map((m) => m.path)]),
    ),
  )
  const current = profiles.find((p) => p.id === id) || profiles[0]
  const find = async (folder = false) => {
    let dir: string | null = null
    if (folder) {
      try {
        dir = await pick('folder')
      } catch (e) {
        fail(e)
        return
      }
      if (!dir) return
    }
    const data = await run<Discovery>('检查 ME3 配置和游戏插件', {
      op: 'discover',
      mode: 'mods',
      paths: dir ? [dir] : [],
    })
    if (!data) return
    showAll()
    set({ gameScan: data })
    const files = [...data.profiles, ...get().profileFiles]
    if (files.length) await showProfiles(files, false)
    change(files.length ? 'profiles' : 'clues')
    toast(
      `找到 ${data.profiles.length} 份配置和 ${data.clues.length} 条线索${data.skipped ? '，部分目录已跳过' : ''}`,
    )
  }
  const pickProfile = async () => {
    showAll()
    change('profiles')
    await browse('me3')
  }
  return (
    <>
      <Header
        title="MOD 管理"
        subtitle={
          scope ? (
            <>
              <span className="ellipsis">{gameName(scope)}</span>
              <button className="inline-link shrink-0" onClick={showAll}>
                全部配置
              </button>
            </>
          ) : (
            '检查共享资源，保留存档和原始配置'
          )
        }
        actions={
          <>
            <Button variant="ghost" onClick={() => set({ manageMods: false })}>
              <ArrowLeft />
              返回游戏库
            </Button>
            <Button variant="outline" onClick={pickProfile}>
              <FolderOpen />
              打开 .me3
            </Button>
            <Menu
              items={[
                { label: '扫描常用位置', icon: ScanSearch, run: () => find() },
                { label: '扫描游戏目录', icon: FolderSearch, run: () => find(true) },
                '-',
                {
                  label: '迁移 ME3 配置和资源',
                  icon: FolderOpen,
                  disabled: !current,
                  run: () => carryProfiles([current.id]),
                },
                { label: '清理规则', icon: ShieldCheck, run: () => set({ ruleSeed: '' }) },
                { label: '本机引用记录', icon: ShieldCheck, run: seeKnown },
              ]}
            >
              <Button>
                <Gamepad2 />
                查找 MOD
                <ChevronDown />
              </Button>
            </Menu>
          </>
        }
      />
      {carry && (
        <Modal
          wide
          title="迁移 ME3 配置和资源"
          subtitle="先选配置，再到备份页逐项勾选资料"
          close={() => carryProfiles(undefined)}
          footer={
            <>
              <span className="muted text-xs">
                已选 {sources.length} 份配置 · 去重后 {fullPaths.length} 个位置
              </span>
              <div className="spacer" />
              <Button
                disabled={!sources.length || fullPaths.length > 300}
                onClick={() => beginTransfer([], fullPaths)}
              >
                带到备份页
              </Button>
            </>
          }
        >
          <Note>
            扫描所选配置、存档和已找到的外部资源，不会自动打包。未找到的引用会单独标出。插件只另存为禁用附件。
          </Note>
          {fullPaths.length > 300 && <Note tone="warn">额外位置超过 300 个，请分批选取。</Note>}
          <div className="path-list">
            {profiles.map((p) => (
              <label key={p.id} className="row gap-3 py-2">
                <Checkbox
                  checked={carry.includes(p.id)}
                  aria-label={'迁移 ' + p.name}
                  onCheckedChange={() =>
                    carryProfiles(carry.includes(p.id) ? carry.filter((id) => id !== p.id) : [...carry, p.id])
                  }
                />
                <div className="min-w-0 grow">
                  <strong className="ellipsis block">{p.name}</strong>
                  <p className="muted text-xs break">{p.path}</p>
                </div>
                <Pill>{p.mods.length} 项资源</Pill>
                <Pill tone={p.saves.length ? 'good' : 'warn'}>{p.saves.length} 份存档</Pill>
              </label>
            ))}
          </div>
          <details className="text-xs mt-2">
            <summary>检查来源位置</summary>
            <div className="path-list">
              {fullPaths.map((p) => (
                <p className="break" key={p}>
                  {p}
                </p>
              ))}
            </div>
          </details>
        </Modal>
      )}
      {!profiles.length && !found && (
        <div className="tool-banner mods-banner">
          <div className="grow min-w-0">
            <h2>先看清哪些配置共用 MOD</h2>
            <p>
              拖入 Mod Engine 3 配置，或扫描游戏目录。
              <br />
              可在副本中单独停用插件，保留其他配置的加载项。
            </p>
            <Button onClick={() => find()}>
              <ScanSearch />
              扫描常用位置
            </Button>
          </div>
          <OrbitArt type="mod" />
        </div>
      )}
      <div className="tool-tabs bar">
        <Tabs
          options={[
            ['profiles', 'ME3 配置', profiles.length],
            ['clues', '插件与修改器线索', clues.length],
          ]}
          value={tab}
          change={change}
        />
        {tab === 'clues' ? (
          <SearchField value={q} onChange={query} placeholder="搜索文件或目录" hotkey />
        ) : (
          !!profiles.length && (
            <button
              className="inline-link"
              onClick={() => showProfiles([current.path, ...get().profileFiles], false)}
            >
              重新检查引用
            </button>
          )
        )}
      </div>
      {tab === 'clues' ? (
        clues.length ? (
          <ClueList list={terms.length ? clues.filter((c) => matches(terms, c.path)) : clues} />
        ) : (
          <Empty
            icon={Gamepad2}
            title="未发现游戏插件线索"
            hint="可以指定游戏文件夹，检查插件、修改器和 MOD 资源。"
          >
            <Button variant="outline" onClick={() => find(true)}>
              选择游戏目录
            </Button>
          </Empty>
        )
      ) : !current ? (
        <Empty
          icon={Gamepad2}
          title="尚未加载配置"
          hint="支持 ME3 v1 的资源包、原生插件与独立存档，其他版本仅供浏览。"
        >
          <button className="inline-link" onClick={pickProfile}>
            选择配置文件
            <ArrowRight size={14} />
          </button>
        </Empty>
      ) : (
        <div className="mod-workbench">
          <div className="profile-list" role="group" aria-label="ME3 配置列表">
            {profiles.map((p) => (
              <button
                title={p.path}
                key={p.id}
                aria-current={current.id === p.id}
                className="row"
                onClick={() => set({ selectedProfile: p.id })}
              >
                {p.error ? <TriangleAlert size={16} /> : <Box size={16} />}
                <span className="ellipsis">{p.name}</span>
                <small>{p.mods.length}</small>
              </button>
            ))}
          </div>
          <Details key={current.id} p={current} />
        </div>
      )}
      {known && (
        <Modal title="本机引用记录" close={() => remembered(undefined)}>
          <Note>
            载入配置时也会检查同目录的其他 .me3 文件。清理软件前会重新读取配置，无法访问时保留上次记录的引用。
          </Note>
          {known.length ? (
            known.map((v) => (
              <div key={v.id} className="process-row">
                <div className="row gap-2">
                  <strong className="ellipsis grow">{leaf(v.path)}</strong>
                  <Pill tone={v.present ? 'good' : 'warn'}>
                    {v.present ? v.count + ' 条引用' : '上次记录'}
                  </Pill>
                  <Button size="sm" variant="ghost" onClick={() => forget(v)}>
                    忘记
                  </Button>
                  {v.present && (
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => {
                        remembered(undefined)
                        showAll()
                        change('profiles')
                        showProfiles([v.path, ...get().profileFiles], false)
                      }}
                    >
                      检查
                    </Button>
                  )}
                </div>
                <p className="muted break">{v.path}</p>
              </div>
            ))
          ) : (
            <Empty title="还没有记录" hint="打开一份 ME3 配置后，将在此保存引用位置。" />
          )}
        </Modal>
      )}
      <div className="footline">
        <Lock size={14} />
        已检查的配置路径会保存在本机，用于保护清理时仍被引用的资源。
      </div>
    </>
  )
}
