import { useEffect, useRef, useState } from 'react'
import {
  Check,
  Globe2,
  HardDrive,
  Images,
  LoaderCircle,
  Palette,
  RefreshCw,
  RotateCcw,
  Search,
  Sparkles,
} from 'lucide-react'
import { defaultFrame, type GameFrame } from '@/lib/gameFrame'
import GameFrameSettings from './GameFrameSettings'
import { call, cancel, jobId } from '@/lib/api'
import { gameName, type Game, type GameEdit, type ArtPolicy, type FillStatus } from '@/lib/games'
import { safe, toast } from '@/lib/state'
import { cleanText } from '@/lib/utils'
import { Button, Checkbox, Input, Modal, Note } from './common'

const options = [
  ['steam', '按 Steam 编号补图', '缺少竖版海报时，只发送 Steam 游戏编号。', Images],
  ['auto', '按编号和名称补图', '没有编号时，用游戏显示名搜索，唯一精确匹配才采用。', Sparkles],
  ['local', '仅使用本地图片', '不再联网。保留已下载的图片和手动选择的封面。', HardDrive],
] as const

export function ArtSettings({
  policy,
  frame,
  games,
  versionFor,
  close,
  apply,
  hasGames,
}: {
  policy: ArtPolicy
  frame: GameFrame
  games: Game[]
  versionFor: (id: string) => string
  close: () => void
  apply: (p: ArtPolicy, bulk: boolean, frame: GameFrame) => void
  hasGames: boolean
}) {
  const [mode, choose] = useState(policy.mode)
  const [appearance, switchTab] = useState(false)
  const [draft, editFrame] = useState(frame)
  const [grid, setGrid] = useState('')
  const [client, setClient] = useState('')
  const [token, setToken] = useState('')
  const [remove, clear] = useState<string[]>([])
  const [saving, busy] = useState(false)
  const save = async (bulk: boolean) => {
    if (saving) return
    if (!bulk && mode === policy.mode && !grid && !client && !token && !remove.length) {
      apply(policy, false, draft)
      return
    }
    busy(true)
    const result = await safe<ArtPolicy>({
      op: 'gameArtPolicy',
      mode,
      extra: grid,
      name: client,
      query: token,
      ids: remove,
    })
    busy(false)
    if (result) apply(result, bulk, draft)
  }
  const forget = (source: string) => (
    <label className="row gap-2">
      <Checkbox
        checked={remove.includes(source)}
        onCheckedChange={(v) => clear((list) => (v ? [...list, source] : list.filter((s) => s !== source)))}
      />
      清除已保存的凭据
    </label>
  )
  return (
    <Modal
      title="封面设置"
      subtitle={
        appearance
          ? '智能主题色会从封面或图标取色。把鼠标移到卡片上可预览动效。'
          : '新旧游戏都优先使用本机图片。自动补图会跳过自选封面和已隐藏的游戏。'
      }
      close={close}
      className="art-settings"
      footer={
        <>
          {appearance ? (
            <Button variant="ghost" onClick={() => editFrame(defaultFrame)}>
              <RotateCcw />
              恢复默认
            </Button>
          ) : (
            hasGames && (
              <Button variant="outline" disabled={saving} onClick={() => save(true)}>
                <RefreshCw />
                {mode === 'local' ? '重新读取本机图片' : '补全缺失封面'}
              </Button>
            )
          )}
          <span className="spacer" />
          <Button variant="ghost" onClick={close}>
            取消
          </Button>
          <Button disabled={saving} onClick={() => save(false)}>
            保存设置
          </Button>
        </>
      }
    >
      <div className="frame-tabs" role="group" aria-label="封面设置分类">
        <button aria-pressed={!appearance} onClick={() => switchTab(false)}>
          <Images size={16} />
          封面来源
        </button>
        <button aria-pressed={appearance} onClick={() => switchTab(true)}>
          <Palette size={16} />
          卡片边框
        </button>
      </div>
      {appearance ? (
        <GameFrameSettings games={games} frame={draft} change={editFrame} versionFor={versionFor} />
      ) : (
        <>
          <div className="art-modes">
            {options.map(([id, label, hint, Icon]) => (
              <button key={id} aria-pressed={mode === id} onClick={() => choose(id)}>
                <Icon size={20} />
                <span>
                  <strong>{label}</strong>
                  <small>{hint}</small>
                </span>
                {mode === id && <Check size={17} />}
              </button>
            ))}
          </div>
          <details className="art-credentials">
            <summary>
              更多在线图库 <small>SteamGridDB · IGDB</small>
            </summary>
            <p className="muted">
              Steam 无需密钥。以下凭据由 Windows 加密保存在本机，仅发送给对应图库。留空可保留原值。
            </p>
            <div className="row">
              <strong>SteamGridDB</strong>
              <span className="spacer" />
              {policy.grid && forget('grid')}
            </div>
            <Input
              autoComplete="new-password"
              type="password"
              maxLength={512}
              disabled={remove.includes('grid')}
              aria-label="SteamGridDB API 密钥"
              placeholder={policy.grid ? '已保存 API 密钥' : 'API 密钥'}
              value={grid}
              onChange={(e) => setGrid(e.target.value)}
            />
            <div className="row">
              <strong>IGDB</strong>
              <span className="spacer" />
              {policy.igdb && forget('igdb')}
            </div>
            <Input
              autoComplete="new-password"
              type="password"
              maxLength={512}
              disabled={remove.includes('igdb')}
              aria-label="IGDB 客户端 ID"
              placeholder={policy.igdb ? '已保存客户端 ID' : 'Twitch 客户端 ID'}
              value={client}
              onChange={(e) => setClient(e.target.value)}
            />
            <Input
              autoComplete="new-password"
              type="password"
              maxLength={512}
              disabled={remove.includes('igdb')}
              aria-label="IGDB 访问令牌"
              placeholder={policy.igdb ? '已保存访问令牌' : '应用访问令牌'}
              value={token}
              onChange={(e) => setToken(e.target.value)}
            />
          </details>
          <p className="art-hint">联网时不发送安装路径、存档或 MOD。自动缓存最多 192 MB。</p>
        </>
      )}
    </Modal>
  )
}

type Choice = { key: string; title: string; source: string; src: string; width: number; height: number }
export function ArtPicker({
  game,
  policy,
  edit,
  close,
  reload,
}: {
  game: Game
  policy: ArtPolicy
  edit: GameEdit
  close: () => void
  reload: () => void
}) {
  const [query, change] = useState(gameName(game))
  const [source, select] = useState('steam')
  const [choices, show] = useState<Choice[]>([])
  const [message, say] = useState('')
  const [busy, wait] = useState(false)
  const [saving, save] = useState(false)
  const token = useRef('')
  const local = policy.mode === 'local'
  const stop = () => {
    if (token.current) void cancel(token.current).catch(() => {})
    token.current = ''
  }
  useEffect(() => stop, [])
  const fetch = async (rematch: boolean) => {
    if (busy || saving) return
    const id = (token.current = jobId())
    wait(true)
    show([])
    say('')
    try {
      if (rematch) {
        const result = await call<FillStatus>({ op: 'gameArtFill', id: game.id, flag: true }, undefined, id)
        if (id !== token.current) return
        reload()
        say(
          result === 'updated'
            ? '已更新封面。'
            : result === 'local'
              ? '已找到本地海报。'
              : local
                ? '已重新读取本机图片。'
                : result === 'skipped'
                  ? '已检查本机图片。当前设置未允许按此名称自动补图。'
                  : '没有唯一匹配的海报，可更换关键词搜索。',
        )
      } else {
        const list = await call<Choice[]>(
          { op: 'gameArtSearch', id: game.id, mode: source, query: query.trim() },
          undefined,
          id,
        )
        if (id !== token.current) return
        show(list)
        if (!list.length) say('没有匹配的竖版海报，试试原名或英文名。')
      }
    } catch (e) {
      if (id === token.current) say(cleanText(e))
    } finally {
      if (id === token.current) {
        wait(false)
        token.current = ''
      }
    }
  }
  const choose = async (key: string) => {
    save(true)
    if (await edit(game, { mode: 'chooseArt', name: key })) {
      toast('已保存自选封面')
      close()
    }
    save(false)
  }
  return (
    <Modal
      className="art-picker"
      title={local ? '本地封面' : '在线选图'}
      close={() => {
        stop()
        close()
      }}
      subtitle={local ? '“封面设置”中已关闭联网。' : '只向所选图库发送搜索词。点击海报即可保存为自选封面。'}
      footer={
        <>
          {!game.prefs.cover && (
            <Button variant="outline" disabled={busy || saving} onClick={() => fetch(true)}>
              <RefreshCw />
              {local ? '重新读取本机图片' : '重新匹配'}
            </Button>
          )}
          <span className="spacer" />
          <Button
            variant="ghost"
            onClick={() => {
              stop()
              close()
            }}
          >
            {busy ? '停止并关闭' : '关闭选图'}
          </Button>
        </>
      }
    >
      {!local && (
        <>
          <div className="art-sources">
            {Object.entries({
              steam: 'Steam',
              ...(policy.grid ? { grid: 'SteamGridDB' } : {}),
              ...(policy.igdb ? { igdb: 'IGDB' } : {}),
            }).map(([id, title]) => (
              <button
                key={id}
                disabled={busy}
                aria-pressed={source === id}
                onClick={() => {
                  select(id)
                  show([])
                  say('')
                }}
              >
                {title}
              </button>
            ))}
          </div>
          <form
            className="row gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              if (query.trim()) void fetch(false)
            }}
          >
            <Input
              value={query}
              onChange={(e) => change(e.target.value)}
              disabled={busy}
              maxLength={100}
              aria-label="封面搜索词"
              placeholder="输入游戏名称"
            />
            <Button type="submit" disabled={busy || saving || !query.trim()}>
              <Search />
              搜索封面
            </Button>
          </form>
        </>
      )}
      {busy ? (
        <div className="art-hint row gap-2" role="status">
          <LoaderCircle size={16} className="animate-spin" />
          正在查找高清封面…
        </div>
      ) : message ? (
        <p role="status" className="art-hint">
          {message}
        </p>
      ) : choices.length ? (
        <div className="art-picks">
          {choices.map((c) => (
            <button key={c.key} disabled={saving} onClick={() => choose(c.key)} title={c.title}>
              <img src={c.src} alt="" draggable={false} />
              <strong>{c.title}</strong>
              <small>
                {c.width} × {c.height}
              </small>
            </button>
          ))}
        </div>
      ) : local ? (
        <Note>点击详情页的“更换封面”可直接选择 JPG、PNG 或 WebP。</Note>
      ) : (
        <p className="art-hint row gap-2">
          <Globe2 size={15} />
          {game.prefs.cover
            ? '已有自选封面，选中新图后才会替换。'
            : '也可以在游戏库的封面设置里配置其他图库。'}
        </p>
      )}
    </Modal>
  )
}
