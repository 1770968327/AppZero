import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { useReducedMotion } from '@/lib/media'
import {
  ArrowDownUp,
  Check,
  ChevronDown,
  Eye,
  FolderOpen,
  Grid2X2,
  Images,
  Plus,
  Puzzle,
  ScanSearch,
  Square,
  Star,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  Header,
  IconButton,
  Loading,
  Menu,
  Modal,
  SearchField,
} from '@/components/common'
import { Foil, GameCard } from '@/components/GameCard'
import { maxFavoriteMoveMs, tapSpring, useFavoriteMotion } from '@/components/gameMotion'
import { ArtSettings } from '@/components/GameCovers'
import GameDetails from '@/components/GameDetails'
import { call, cancel, jobId, pick } from '@/lib/api'
import { fail, get, run, safe, set, toast, useAZ } from '@/lib/state'
import { type ArtPolicy, type FillStatus, type Game, type GameEdit, gameName, profilesFor } from '@/lib/games'
import { readFrame, saveFrame } from '@/lib/gameFrame'
import type { Profile } from '@/lib/types'
import { matches, searchTerms } from '@/lib/utils'
import Mods from './Mods'

type Catalogue = { games: Game[]; profiles: Profile[]; artwork: ArtPolicy }
type Candidates = { games: Game[]; existing: string[]; limited: boolean }

const filters = [
  ['all', '全部', null],
  ['favorites', '收藏', Star],
  ['mods', '有 MOD', Puzzle],
] as const
const orders = ['默认排序', '按名称', '按平台', '按已知大小'] as const
const sizes = ['大卡片', '标准卡片', '紧凑卡片'] as const
const gameNames = new Intl.Collator('zh-CN', { numeric: true })
function preference(key: string, max: number, initial: number) {
  try {
    const value = Number(localStorage.getItem('appzero:games:' + key) ?? initial)
    if (Number.isInteger(value) && value >= 0 && value <= max) return value
  } catch {
    /* Use the default when browser storage is unavailable. */
  }
  return initial
}
function remember(key: string, value: number) {
  try {
    localStorage.setItem('appzero:games:' + key, String(value))
  } catch {
    toast('视图设置仅在本次运行中生效')
  }
}

function ConfirmGames({
  candidates,
  close,
  added,
}: {
  candidates: Candidates
  close: () => void
  added: () => void
}) {
  const [selected, choose] = useState<string[]>(candidates.games.length === 1 ? [candidates.games[0].id] : [])
  const add = async () => {
    if (await run('正在添加本地游戏', { op: 'gameAdd', ids: selected }, false)) {
      added()
      toast(`已添加 ${selected.length} 款本地游戏`)
    }
  }
  return (
    <Modal
      title="添加本地游戏"
      subtitle="请勾选游戏本体，跳过工具和辅助程序。添加时不会运行程序。"
      close={close}
      footer={
        <>
          <button
            className="inline-link"
            onClick={() =>
              choose(selected.length === candidates.games.length ? [] : candidates.games.map((g) => g.id))
            }
          >
            {selected.length === candidates.games.length ? '取消全选' : '全选'}
          </button>
          <div className="spacer" />
          <Button variant="outline" onClick={close}>
            取消
          </Button>
          <Button disabled={!selected.length} onClick={add}>
            添加所选 · {selected.length}
          </Button>
        </>
      }
    >
      {candidates.limited && <p className="warn-text">已达到扫描上限，请分目录添加。</p>}
      {candidates.games.map((g) => (
        <div key={g.id} className="game-add-row">
          <Checkbox
            aria-label={'添加 ' + g.title}
            checked={selected.includes(g.id)}
            onCheckedChange={(v) => choose((s) => (v ? [...s, g.id] : s.filter((id) => id !== g.id)))}
          />
          <button
            className="min-w-0 text-left grow"
            onClick={() => choose((s) => (s.includes(g.id) ? s.filter((id) => id !== g.id) : [...s, g.id]))}
          >
            <strong>{g.title}</strong>
            <p className="break muted">{g.exe}</p>
          </button>
        </div>
      ))}
    </Modal>
  )
}

export default function Games() {
  const manage = useAZ((s) => s.manageMods),
    drop = useAZ((s) => s.gameDrop)
  // Pointer-driven cards follow the in-app switch independently of OS page transitions.
  const cardMotion = useAZ((s) => s.settings.motion)
  const reduced = useReducedMotion()
  const cursor = useId()
  const [data, loaded] = useState<Catalogue>()
  const [error, setError] = useState(false)
  const [scanning, scan] = useState(false)
  const [version, renew] = useState(jobId)
  const [artVersions, updateArt] = useState<Record<string, string>>({})
  const [showArt, configureArt] = useState(false)
  const [frame, setFrame] = useState(readFrame)
  const versionFor = (id: string) => artVersions[id] ?? version
  const [fill, queue] = useState<{ games: Game[]; policy: ArtPolicy; bulk: boolean }>()
  const [progress, report] = useState<{ current: number; total: number }>()
  const reload = useCallback((id: string) => updateArt((v) => ({ ...v, [id]: jobId() })), [])
  const [query, search] = useState('')
  const [filter, choose] = useState<(typeof filters)[number][0]>('all')
  const [sort, order] = useState(() => preference('sort', orders.length - 1, 0))
  const [size, resize] = useState(() => preference('size', sizes.length - 1, 1))
  const [selected, select] = useState<string>()
  const [hidden, showHidden] = useState(false)
  const [candidates, confirm] = useState<Candidates>()
  const wall = useRef<HTMLDivElement>(null)
  const lastStar = useRef<{ id: string; x: number; y: number; time: number } | null>(null)
  const top = useRef(0)
  const generation = useRef(0)
  const active = data?.games.find((g) => g.id === selected)
  const refresh = useCallback(async (notify = false) => {
    const token = ++generation.current
    scan(true)
    setError(false)
    try {
      const next = await call<Catalogue>({ op: 'gameList', flag: notify })
      if (token !== generation.current) return
      loaded(next)
      renew(jobId())
      updateArt({})
      queue({ games: next.games, policy: next.artwork, bulk: false })
      if (notify) toast(`已识别 ${next.games.length} 款本地游戏`)
    } catch (e) {
      if (token !== generation.current) return
      setError(true)
      fail(e)
    } finally {
      if (token === generation.current) scan(false)
    }
  }, [])
  const inspect = async (paths: string[]) => {
    const result = await run<Candidates>('识别游戏程序', { op: 'gameCandidates', paths })
    if (!result || get().page !== 'mods' || get().manageMods) return
    if (result.games.length) confirm(result)
    else if (result.existing.length) {
      const found = data?.games.find((g) => g.id === result.existing[0])
      if (found?.prefs.hidden) showHidden(true)
      else select(result.existing[0])
      toast('游戏已在库中')
    } else toast('没有找到有效的游戏程序，请选择本地游戏 EXE 或指向它的无参数快捷方式')
  }
  const browse = async (folder = false) => {
    try {
      const path = await pick(folder ? 'folder' : 'game')
      if (path) await inspect([path])
    } catch (e) {
      fail(e)
    }
  }
  useEffect(() => {
    report(undefined)
    if (!fill || scanning || manage) return
    const { games, policy, bulk } = fill
    const todo = games.filter(
      (g) =>
        !g.prefs.cover &&
        !g.prefs.hidden &&
        (bulk || policy.mode === 'auto' || (policy.mode === 'steam' && (g.artId || g.platform === 'Steam'))),
    )
    let stopped = false,
      token: ReturnType<typeof jobId> | '' = '',
      updated = 0,
      errors = 0,
      missing = 0
    const run = async () => {
      for (const [i, g] of todo.entries()) {
        if (stopped) return
        token = jobId()
        if (bulk) report({ current: i + 1, total: todo.length })
        try {
          const result = await call<FillStatus>(
            { op: 'gameArtFill', id: g.id, mode: bulk ? 'missing' : '' },
            undefined,
            token,
          )
          if (stopped) return
          if (result === 'updated') updated++
          if (result === 'missing') missing++
          if (bulk || result === 'updated') reload(g.id)
        } catch {
          if (!stopped) errors++
        } finally {
          token = ''
        }
      }
      if (stopped) return
      if (bulk)
        toast(
          `已检查 ${todo.length} 款游戏，补全 ${updated} 张海报${missing ? '，' + missing + ' 款未匹配' : ''}${errors ? '，' + errors + ' 款读取失败' : ''}`,
          errors > 0,
        )
      report(undefined)
    }
    const delay = window.setTimeout(() => void run(), bulk ? 0 : 800)
    return () => {
      stopped = true
      window.clearTimeout(delay)
      if (token) void cancel(token).catch(() => {})
    }
  }, [fill, scanning, manage, reload])
  useEffect(() => {
    if (manage) {
      select(undefined)
      return
    }
    void refresh()
    return () => {
      generation.current++
    }
  }, [manage, refresh])
  useEffect(() => {
    if (!manage && drop && !scanning && data) {
      set({ gameDrop: undefined })
      void inspect(drop)
    }
  }, [drop, manage, scanning, data])
  useLayoutEffect(() => {
    if (wall.current) wall.current.scrollTop = top.current
  }, [manage])
  useLayoutEffect(() => {
    if (wall.current) wall.current.scrollTop = 0
  }, [query, filter, sort, size])
  const catalogue = useMemo(() => {
    const visible: Game[] = [],
      hidden: Game[] = []
    const links = new Map<string, Profile[]>()
    for (const game of data?.games ?? []) {
      if (game.prefs.hidden) {
        hidden.push(game)
        continue
      }
      visible.push(game)
      links.set(game.id, profilesFor(game, data!.profiles))
    }
    return { visible, hidden, links }
  }, [data])
  const shown = useMemo(() => {
    const terms = searchTerms(query)
    return catalogue.visible
      .filter((g) => {
        if (filter === 'favorites' && !g.prefs.favorite) return false
        if (filter === 'mods' && !catalogue.links.get(g.id)?.length) return false
        return !terms.length || matches(terms, gameName(g), g.title, g.platform, g.exe)
      })
      .sort((a, b) => {
        const primary =
          sort === 0
            ? Number(b.prefs.favorite) - Number(a.prefs.favorite) || b.lastPlayed - a.lastPlayed
            : sort === 2
              ? a.platform.localeCompare(b.platform)
              : sort === 3
                ? b.bytes - a.bytes
                : 0
        return primary || gameNames.compare(gameName(a), gameName(b))
      })
  }, [query, filter, sort, catalogue])
  const clear = () => {
    choose('all')
    search('')
  }
  const prepareFavorite = useFavoriteMotion(
    wall,
    shown,
    cardMotion && sort === 0 && filter !== 'favorites' && !manage,
  )
  const edit = useCallback<GameEdit>(
    async (game, patch) => {
      const result = await safe<Game>({ op: 'gameEdit', id: game.id, ...patch })
      if (result) {
        if (patch.mode === 'favorite' && result.prefs.favorite !== game.prefs.favorite)
          prepareFavorite(game.id)
        loaded((d) => d && { ...d, games: d.games.map((g) => (g.id === game.id ? result : g)) })
        if (patch.mode === 'cover' || patch.mode === 'chooseArt') reload(game.id)
        if (patch.mode === 'link') void refresh()
      }
      return result
    },
    [prepareFavorite, refresh, reload],
  )
  const toggle = useCallback((g: Game) => void edit(g, { mode: 'favorite', flag: !g.prefs.favorite }), [edit])
  const manager = (target?: Game) => {
    top.current = wall.current?.scrollTop ?? 0
    set({ manageMods: target ?? 'all' })
  }
  if (manage) return <Mods game={manage === 'all' ? undefined : manage} />
  return (
    <div className="games-page">
      <Header
        title="本地游戏"
        actions={
          <>
            <SearchField value={query} onChange={search} placeholder="搜索游戏" hotkey />
            <Button variant="outline" onClick={() => manager()}>
              <Puzzle /> MOD 管理
            </Button>
            <div className="game-scan" aria-busy={scanning}>
              <Button disabled={scanning} onClick={() => refresh(true)}>
                <ScanSearch />
                {scanning ? '扫描中' : '扫描游戏'}
              </Button>
              <Menu
                items={[
                  { label: '选择游戏目录', icon: FolderOpen, run: () => browse(true) },
                  { label: '手动添加游戏', icon: Plus, run: () => browse() },
                  '-',
                  { label: '封面设置', icon: Images, run: () => configureArt(true) },
                  { label: '已隐藏的游戏', icon: Eye, run: () => showHidden(true) },
                ]}
              >
                <Button aria-label="更多游戏操作">
                  <ChevronDown />
                </Button>
              </Menu>
            </div>
          </>
        }
      >
        <span className="games-count" title="本机可见游戏">
          {data ? catalogue.visible.length : '…'}
        </span>
      </Header>
      <div className="bar game-tools">
        <div className="tabs" role="group" aria-label="游戏筛选">
          <div className="tab-list">
            {filters.map(([id, label, Icon]) => (
              <button key={id} aria-pressed={filter === id} onClick={() => choose(id)}>
                {filter === id && (
                  <motion.i
                    aria-hidden
                    layoutId={cardMotion && !reduced ? cursor : undefined}
                    transition={tapSpring}
                  />
                )}
                {Icon && <Icon size={17} />}
                <span>{label}</span>
              </button>
            ))}
          </div>
        </div>
        <div className="row">
          {progress && (
            <button
              className="game-fill-progress"
              title={`正在补全封面 ${progress.current}/${progress.total}，点击停止`}
              aria-label="停止补图"
              aria-description={`正在补全封面，第 ${progress.current} 款，共 ${progress.total} 款`}
              onClick={() => queue(undefined)}
            >
              <span
                aria-hidden
                className="game-fill-meter"
                style={{ transform: `scaleX(${progress.current / progress.total})` }}
              />
              <span className="num">
                {progress.current}/{progress.total}
              </span>
              <Square size={10} fill="currentColor" />
              <span>停止</span>
            </button>
          )}
          <button
            className="game-sort art-trigger"
            disabled={!data}
            onClick={() => configureArt(true)}
            aria-label="封面设置"
          >
            <Images size={16} />
            <span>封面设置</span>
          </button>
          <Menu
            items={orders.map((label, i) => ({
              label,
              icon: i === sort ? Check : undefined,
              run: () => {
                order(i)
                remember('sort', i)
              },
            }))}
          >
            <button className="game-sort" aria-label="游戏排序">
              <ArrowDownUp size={16} />
              {orders[sort]}
              <ChevronDown size={14} />
            </button>
          </Menu>
          <span className="window-divider" />
          <Menu
            items={sizes.map((label, i) => ({
              label,
              icon: i === size ? Check : undefined,
              run: () => {
                resize(i)
                remember('size', i)
              },
            }))}
          >
            <button className="icon-btn" aria-label="卡片大小" title="卡片大小">
              <Grid2X2 size={18} />
            </button>
          </Menu>
        </div>
      </div>
      {!data && !error ? (
        <Loading text="正在读取本机游戏…" />
      ) : !data ? (
        <Empty title="游戏库读取失败">
          <Button onClick={() => refresh()}>重试</Button>
        </Empty>
      ) : !catalogue.visible.length ? (
        <div className="game-welcome">
          <div className="foil-stack" aria-hidden>
            <Foil />
            <Foil />
            <Foil />
          </div>
          <h2>{catalogue.hidden.length ? '所有游戏都已隐藏' : '添加你的第一款游戏'}</h2>
          <p>
            {catalogue.hidden.length
              ? '恢复显示后即可在这里查看。'
              : '未发现已安装的 Steam 或 Epic 游戏。拖入游戏程序、快捷方式或文件夹即可添加。'}
          </p>
          <div className="row gap-3">
            {catalogue.hidden.length > 0 ? (
              <Button onClick={() => showHidden(true)}>
                <Eye />
                恢复显示
              </Button>
            ) : (
              <>
                <Button onClick={() => browse(true)}>
                  <FolderOpen />
                  选择游戏目录
                </Button>
                <Button variant="outline" onClick={() => browse()}>
                  <Plus />
                  手动添加游戏
                </Button>
              </>
            )}
          </div>
        </div>
      ) : !shown.length ? (
        <Empty
          title={query ? '没有匹配的游戏' : filter === 'mods' ? '还没有关联 MOD 的游戏' : '还没有收藏的游戏'}
          hint={filter === 'mods' ? '在游戏详情中关联 ME3 配置，或进入 MOD 管理扫描。' : undefined}
        >
          <button className="inline-link" onClick={clear}>
            查看全部游戏
          </button>
        </Empty>
      ) : (
        <div className="game-scroll" ref={wall}>
          <div
            className="game-grid"
            data-size={size}
            onClickCapture={(event) => {
              // A second press at the old star position can land on a passing
              // cover or on the game that just filled the gap.
              if (!event.detail) return
              const { clientX: x, clientY: y, timeStamp: time } = event
              const tile = (event.target as Element)
                .closest('.game-star')
                ?.closest<HTMLElement>('[data-game-id]')
              const id = tile?.dataset.gameId
              const last = lastStar.current
              if (
                last &&
                (id !== last.id || tile?.dataset.reordering) &&
                time - last.time < maxFavoriteMoveMs &&
                Math.hypot(x - last.x, y - last.y) < 8
              ) {
                event.stopPropagation()
                return
              }
              lastStar.current = id ? { id, x, y, time } : null
            }}
          >
            {shown.map((g) => (
              <GameCard
                key={g.id}
                game={g}
                version={versionFor(g.id)}
                frame={frame}
                selected={selected === g.id}
                reduce={!cardMotion}
                open={select}
                star={toggle}
              />
            ))}
          </div>
        </div>
      )}
      <AnimatePresence>
        {showArt && data && (
          <ArtSettings
            key="art-settings"
            policy={data.artwork}
            frame={frame}
            games={shown.length ? shown : catalogue.visible}
            versionFor={versionFor}
            hasGames={catalogue.visible.some((g) => !g.prefs.cover)}
            close={() => configureArt(false)}
            apply={(policy, bulk, nextFrame) => {
              const saved = frame === nextFrame || saveFrame(nextFrame)
              setFrame(nextFrame)
              configureArt(false)
              if (bulk || data.artwork !== policy) {
                loaded((d) => d && { ...d, artwork: policy })
                queue({ games: data.games, policy, bulk })
              }
              if (!saved) toast('边框设置仅在本次运行中生效')
              else if (!bulk) toast('已保存封面设置')
            }}
          />
        )}
        {active && (
          <GameDetails
            key={active.id}
            game={active}
            policy={data!.artwork}
            reload={() => reload(active.id)}
            edit={edit}
            version={versionFor(active.id)}
            profiles={catalogue.links.get(active.id) ?? []}
            manage={manager}
            close={() => select(undefined)}
          />
        )}
        {candidates && (
          <ConfirmGames
            key="add"
            candidates={candidates}
            close={() => confirm(undefined)}
            added={() => {
              confirm(undefined)
              clear()
              void refresh()
            }}
          />
        )}
        {hidden && (
          <Modal
            key="hidden"
            title="已隐藏的游戏"
            subtitle="隐藏仅影响游戏库的显示，游戏文件不会改变。"
            close={() => showHidden(false)}
          >
            {catalogue.hidden.length ? (
              catalogue.hidden.map((g) => (
                <div className="game-add-row" key={g.id}>
                  <div className="grow min-w-0">
                    <strong>{gameName(g)}</strong>
                    <p className="muted break">{g.location}</p>
                  </div>
                  <IconButton
                    label={'恢复显示 ' + gameName(g)}
                    onClick={() => edit(g, { mode: 'hidden', flag: false })}
                  >
                    <Eye size={18} />
                  </IconButton>
                </div>
              ))
            ) : (
              <Empty icon={Eye} title="没有隐藏的游戏" />
            )}
          </Modal>
        )}
      </AnimatePresence>
    </div>
  )
}
