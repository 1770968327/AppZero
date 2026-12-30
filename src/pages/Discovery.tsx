import { useState, useEffect, useMemo } from 'react'
import {
  History,
  RotateCw,
  ArrowRight,
  FileSearch,
  FolderOpen,
  HardDrive,
  CircleCheck,
  CircleAlert,
  ScanSearch,
  Search,
  Shield,
  ArrowUpRight,
} from 'lucide-react'
import {
  Button,
  Count,
  Empty,
  Glyph,
  Header,
  IconButton,
  Modal,
  Note,
  Pill,
  SearchField,
  Tabs,
  VirtualList,
} from '@/components/common'
import { OrbitArt } from '@/components/artwork'
import { fail, mergeApps, plan, reveal, run, safe, set, showProfiles, useAZ, toast } from '@/lib/state'
import { pick } from '@/lib/api'
import { dateTime, leaf, locked, matches, searchTerms } from '@/lib/utils'
import type { AppInfo, Discovery as FindingSet, Finding } from '@/lib/types'

export function ClueList({ list }: { list: Finding[] }) {
  return (
    <VirtualList
      height={70}
      reset={String(list.length)}
      items={list}
      itemKey={(r) => r.path + r.group}
      render={(r) => (
        <div className="tool-row">
          <span className="small-mark">
            <FileSearch />
          </span>
          <div className="grow min-w-0">
            <div className="row gap-2">
              <strong className="ellipsis">{leaf(r.path)}</strong>
              <Pill>
                {(
                  { mod: '游戏文件', link: '失效快捷方式', name: '同名目录', orphan: '疑似残留' } as Record<
                    string,
                    string
                  >
                )[r.group] || '线索'}
              </Pill>
            </div>
            <p className="ellipsis" title={r.reason + ' · ' + r.path}>
              {r.reason} · {r.path}
            </p>
          </div>
          <IconButton label="查看文件位置" onClick={() => reveal(r.path, true)}>
            <FolderOpen size={17} />
          </IconButton>
        </div>
      )}
    />
  )
}

type Trail = {
  app: AppInfo
  eligible: boolean
  current: number
  location: string
  conclusion: string
  reason: string
  ignored: boolean
  lines: { time: number; title: string; detail: string }[]
}
type TrailList = { archived: AppInfo[]; ignored: string[] }
type View = 'missing' | 'invalid' | 'portable' | 'clue'
export default function Discovery() {
  const data = useAZ((s) => s.scan),
    revision = useAZ((s) => s.revision),
    apps = useAZ((s) => s.apps),
    path = useAZ((s) => s.componentQuery)
  const refreshing = useAZ((s) => s.refreshing)
  const [missing, load] = useState<AppInfo[]>([]),
    [q, search] = useState('')
  const [scope, scopeSet] = useState<'quick' | 'deep' | 'folder'>(path ? 'folder' : 'quick')
  const [root, choose] = useState(path),
    [query, needle] = useState(''),
    [detail, open] = useState(false)
  const [tab, change] = useState<View>(data ? 'portable' : 'missing')
  const bad = useMemo(() => apps.filter((a) => a.kind === 'desktop' && a.invalid && !locked(a)), [apps])
  const portable = useMemo(() => apps.filter((a) => a.kind === 'portable'), [apps])
  const clues = data?.clues || []
  const [marks, storeMarks] = useState<TrailList>({ archived: [], ignored: [] }),
    [past, showPast] = useState(false),
    [trail, showTrail] = useState<Trail>(),
    [pastQuery, filterPast] = useState('')
  const { history, archives, ignored } = useMemo(() => {
    const ignored = new Set(marks.ignored)
    const candidates = [...missing, ...(data?.orphans || [])]
    const seen = new Set<string>()
    const archives = [...marks.archived, ...candidates.filter((a) => ignored.has(a.id))].filter((a) => {
      if (seen.has(a.id)) return false
      seen.add(a.id)
      return true
    })
    return { history: candidates.filter((a) => !ignored.has(a.id)), archives, ignored }
  }, [missing, data, marks])
  const archiveResults = useMemo(() => {
    if (!past) return []
    const terms = searchTerms(pastQuery)
    return terms.length ? archives.filter((a) => matches(terms, a.name, a.location, a.registry)) : archives
  }, [past, archives, pastQuery])
  const ScopeIcon = scope === 'deep' ? HardDrive : scope === 'folder' ? FolderOpen : ScanSearch
  const inspect = async (id: string, hide?: boolean) => {
    const record = await run<Trail>(
      '核对旧登记与当前归属',
      { op: hide === undefined ? 'trail' : 'trailToggle', id, flag: hide },
      false,
    )
    if (!record) return
    showPast(false)
    if (hide === undefined) {
      showTrail(record)
      return
    }
    const info = await safe<TrailList>({ op: 'trailList' })
    if (info) storeMarks(info)
    showTrail(undefined)
    if (!hide) change('missing')
    toast(hide ? '已忽略，可在旧线索中找回' : '已取消忽略')
  }
  useEffect(() => {
    let live = true
    void safe<TrailList>({ op: 'trailList' }).then((v) => {
      if (live && v) storeMarks(v)
    })
    return () => {
      live = false
    }
  }, [revision, data])
  useEffect(() => {
    let live = true
    safe<AppInfo[]>({ op: 'missing' }).then((v) => {
      if (live && v) {
        load(v)
        if (!data && tab === 'missing' && !v.length && bad.length) change('invalid')
      }
    })
    return () => {
      live = false
    }
  }, [revision])
  useEffect(() => {
    if (path) {
      scopeSet('folder')
      choose(path)
    }
  }, [path])
  const folder = async () => {
    try {
      const dir = await pick('folder')
      if (dir) {
        choose(dir)
        scopeSet('folder')
      }
    } catch (e) {
      fail(e)
    }
  }
  const scan = async () => {
    let dir = root
    if (scope === 'folder' && !dir) {
      try {
        dir = (await pick('folder')) || ''
      } catch (e) {
        fail(e)
        return
      }
      if (!dir) return
      choose(dir)
    }
    const result = await run<FindingSet>('检查残留与绿色程序', {
      op: 'discover',
      mode: scope === 'deep' ? 'deep' : 'quick',
      paths: scope === 'folder' ? [dir] : [],
      query,
    })
    if (!result) return
    set({ scan: result })
    mergeApps(result.programs)
    search('')
    change(
      missing.length || result.orphans.length
        ? 'missing'
        : bad.length
          ? 'invalid'
          : result.programs.length
            ? 'portable'
            : 'clue',
    )
    toast(
      `已检查 ${result.scanned.toLocaleString()} 个位置，发现 ${result.programs.length} 款绿色程序和 ${result.clues.length} 条线索`,
    )
  }
  const programs = tab === 'missing' ? history : tab === 'invalid' ? bad : portable
  const visible = useMemo(() => {
    const terms = searchTerms(q)
    return terms.length && tab !== 'clue'
      ? programs.filter((a) => matches(terms, a.name, a.location, a.publisher, a.issue))
      : programs
  }, [programs, q, tab])
  const visibleClues = useMemo(() => {
    const terms = searchTerms(q)
    return terms.length && tab === 'clue' ? clues.filter((c) => matches(terms, c.path, c.reason)) : clues
  }, [clues, q, tab])
  const status =
    tab === 'missing'
      ? '没有历史卸载记录'
      : tab === 'invalid'
        ? '未发现失效的卸载登记'
        : tab === 'portable'
          ? '未发现绿色程序'
          : '暂无待核对线索'
  const hint =
    tab === 'missing'
      ? '轻卸会在清单刷新时比对卸载登记，也可扫描以前留下的目录。'
      : tab === 'invalid'
        ? '卸载程序缺失时，可在这里预演移除失效登记。'
        : tab === 'portable'
          ? '可扫描常用目录，或将程序拖入窗口。'
          : '可输入曾卸载的软件名，再扫描对应磁盘或文件夹。'
  return (
    <>
      <Header
        title="残留扫描"
        subtitle="找回卸载历史，识别绿色程序与遗留文件"
        actions={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                filterPast('')
                showPast(true)
              }}
            >
              <History />
              旧线索{archives.length ? ' · ' + archives.length : ''}
            </Button>
            <Button variant="outline" onClick={folder}>
              <FolderOpen />
              选择目录
            </Button>
          </>
        }
      />
      <div className="tool-banner" data-mode={scope}>
        <div className="grow min-w-0">
          <Tabs
            mini
            value={scope}
            change={(v) => {
              if (v === 'folder' && !root) folder()
              else scopeSet(v)
            }}
            options={[
              ['quick', '快速扫描'],
              ['deep', '跨盘深度扫描'],
              ['folder', '指定目录'],
            ]}
          />
          <p className="row gap-2 scan-scope" aria-live="polite">
            <ScopeIcon size={16} aria-hidden />
            <span key={scope} className="ellipsis" title={scope === 'folder' ? root : ''}>
              {scope === 'quick'
                ? '检查应用数据、常用安装位置、开始菜单和桌面。'
                : scope === 'deep'
                  ? '遍历所有本地固定磁盘，跳过系统保护目录和链接。'
                  : root || '选择一个要检查的目录'}
            </span>
          </p>
          <div className="row gap-3">
            <SearchField value={query} onChange={needle} placeholder="可选，输入曾卸载的软件或目录名" />
            <Button disabled={refreshing} onClick={scan}>
              <ScanSearch />
              {data ? '重新扫描' : '开始扫描'}
            </Button>
          </div>
        </div>
        <OrbitArt />
      </div>
      {data && (
        <div className="scan-meta row gap-2">
          {data.limited ? (
            <CircleAlert size={16} className="warn-text" />
          ) : (
            <CircleCheck size={16} className="good-text" />
          )}
          <span className="ellipsis">
            已检查{' '}
            <b>
              <Count value={data.scanned} />
            </b>{' '}
            项 · 跳过 {data.skipped} 项{data.limited ? ' · 已达扫描上限' : ''}
          </span>
          <button className="inline-link" onClick={() => open(true)}>
            扫描范围
          </button>
          <div className="spacer" />
          {data.profiles.length > 0 && (
            <button className="inline-link" onClick={() => showProfiles(data.profiles)}>
              打开 {data.profiles.length} 份 ME3 配置
              <ArrowRight size={14} />
            </button>
          )}
        </div>
      )}
      <div className="tool-tabs bar">
        <Tabs
          value={tab}
          change={(t) => {
            change(t)
            search('')
          }}
          options={[
            ['missing', '历史残留', history.length],
            ['invalid', '失效登记', bad.length],
            ['portable', '绿色软件', portable.length],
            ['clue', '待核对', clues.length],
          ]}
        />
        <SearchField placeholder="筛选结果" value={q} onChange={search} hotkey />
      </div>
      {!(tab === 'clue' ? visibleClues : visible).length ? (
        <Empty
          icon={q ? Search : Shield}
          title={q ? '没有匹配结果' : status}
          hint={q ? '试试其他关键词。' : hint}
        />
      ) : tab === 'clue' ? (
        <ClueList list={visibleClues} />
      ) : (
        <VirtualList
          items={visible}
          height={69}
          itemKey={(a) => a.id}
          reset={tab + q}
          render={(a) => (
            <div className="tool-row">
              <Glyph app={a} />
              <div className="grow min-w-0">
                <div className="row gap-2">
                  <strong className="ellipsis block">{a.name}</strong>
                  {a.kind === 'orphan' && <Pill tone="warn">失效路径</Pill>}
                </div>
                <p className="ellipsis" title={a.location || a.registry}>
                  {tab === 'invalid' ? a.issue : a.location || a.registry || a.publisher}
                </p>
              </div>
              {tab === 'missing' ? (
                <>
                  <Button variant="ghost" size="sm" onClick={() => inspect(a.id)}>
                    查看来历
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => plan([a.id], a.kind === 'orphan' ? 'orphan' : 'remains')}
                  >
                    {a.kind === 'orphan' ? '预演孤立缓存' : '复查残留'}
                    <ArrowRight />
                  </Button>
                </>
              ) : (
                <>
                  {tab === 'invalid' && (
                    <Button variant="ghost" size="sm" onClick={() => plan([a.id], 'entry')}>
                      仅移除登记
                    </Button>
                  )}
                  <Button variant="outline" size="sm" onClick={() => set({ detail: a })}>
                    查看详情
                    <ArrowUpRight />
                  </Button>
                </>
              )}
            </div>
          )}
        />
      )}
      <div className="footline">
        <Shield size={14} />
        {tab === 'clue'
          ? '同名目录或特征仅作线索，不能仅据此判定文件可删。'
          : tab === 'portable'
            ? '绿色程序只加入本次清单，移除前需要逐项预演。'
            : tab === 'invalid'
              ? '登记失效不代表程序文件均可删除。'
              : '移除前会检查重装、共享归属和个人数据。'}
      </div>
      {past && (
        <Modal
          title="旧线索与已忽略项"
          subtitle="这里只保留记录，处理前需要重新检查"
          close={() => showPast(false)}
        >
          <SearchField value={pastQuery} onChange={filterPast} placeholder="搜索旧位置或名称" />
          {archiveResults.length ? (
            <div className="trail-archives">
              <VirtualList
                items={archiveResults}
                reset={pastQuery}
                itemKey={(a) => a.id}
                height={66}
                render={(a) => (
                  <button className="tool-row w-full text-left" onClick={() => inspect(a.id)}>
                    <div className="min-w-0 grow">
                      <strong className="ellipsis block">{a.name}</strong>
                      <p className="ellipsis">{a.location || a.registry}</p>
                    </div>
                    <Pill>{ignored.has(a.id) ? '已忽略' : '历史记录'}</Pill>
                    <ArrowRight size={16} />
                  </button>
                )}
              />
            </div>
          ) : (
            <p className="muted mt-4" role="status">
              {archives.length ? '没有匹配的旧线索，请尝试其他关键词。' : '没有已忽略或已归档的线索。'}
            </p>
          )}
        </Modal>
      )}
      {trail && (
        <Modal
          wide
          title={trail.app.name + ' · 查看来历'}
          subtitle={trail.conclusion}
          close={() => showTrail(undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => inspect(trail.app.id, !trail.ignored)}>
                {trail.ignored ? '取消忽略' : '忽略这条线索'}
              </Button>
              <div className="spacer" />
              <Button variant="outline" onClick={() => inspect(trail.app.id)}>
                <RotateCw />
                重新检查
              </Button>
              <Button
                disabled={!trail.eligible || trail.ignored}
                onClick={() => {
                  showTrail(undefined)
                  void plan([trail.app.id], trail.app.kind === 'orphan' ? 'orphan' : 'remains')
                }}
              >
                重新预演
              </Button>
            </>
          }
        >
          <Note tone={!trail.eligible ? 'warn' : ''}>{trail.reason}</Note>
          <div className="trail-history">
            <section>
              <small>{dateTime(trail.current, true)} · 本次核对</small>
              <h3>{trail.location}</h3>
              <p>{trail.app.location || '未记录原位置'}</p>
              <p>{trail.app.registry}</p>
              {trail.app.kind === 'orphan' && <p>{trail.app.issue}</p>}
            </section>
            {trail.lines.map((line, i) => (
              <section key={i}>
                <small>{line.time ? dateTime(line.time, true) : '时间未知'}</small>
                <h3>{line.title}</h3>
                <p>{line.detail}</p>
              </section>
            ))}
          </div>
        </Modal>
      )}
      {detail && data && (
        <Modal title="扫描范围" close={() => open(false)}>
          <Note tone={data.limited ? 'warn' : ''}>
            扫描到 {data.roots.length} 个根目录，已跳过 {data.skipped} 处无法读取或含链接的位置。
            {data.limited ? '已达到上限，可分目录重新扫描。' : ''}
          </Note>
          <div className="path-list scan-roots">
            {data.roots.map((p) => (
              <p className="break" key={p}>
                <FolderOpen size={16} aria-hidden />
                <span>{p}</span>
              </p>
            ))}
          </div>
        </Modal>
      )}
    </>
  )
}
