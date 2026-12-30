import { useEffect, useMemo, useState, type CSSProperties } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  ArrowRight,
  Check,
  ChevronRight,
  Copy,
  Ellipsis,
  EyeOff,
  Folder,
  FolderOpen,
  FolderPlus,
  Globe2,
  ImagePlus,
  Link2,
  Link2Off,
  LoaderCircle,
  Pencil,
  Play,
  Plus,
  Puzzle,
  RotateCcw,
  Save,
  ShieldCheck,
  X,
} from 'lucide-react'
import { defaultTones, sampleCover, type CoverTones } from '@/lib/gameFrame'
import {
  type Game,
  type ArtPolicy,
  type GameEdit,
  type SaveLocation,
  gameHue,
  gameName,
  pathKey,
  saveLocations,
} from '@/lib/games'
import type { Profile } from '@/lib/types'
import { bytes, leaf } from '@/lib/utils'
import {
  ask,
  beginTransfer,
  copyText,
  fail,
  get,
  reveal,
  safe,
  showProfiles,
  toast,
  useAZ,
} from '@/lib/state'
import { pick } from '@/lib/api'
import { Button, Checkbox, IconButton, Input, Modal, Note } from './common'
import { FavoriteStar, Foil, useGameArt } from './GameCard'
import { ArtPicker } from './GameCovers'
import { gamePress } from './gameMotion'

type Details = { locations: SaveLocation[]; bytes: number }

function LocationPicker({
  locations,
  backup,
  add,
  remove,
  close,
}: {
  locations: SaveLocation[]
  backup: boolean
  add: () => void
  remove: (path: string) => void
  close: () => void
}) {
  const [checked, mark] = useState<string[]>([])
  const paths = Array.from(
    new Set(
      locations.filter((d) => d.available && checked.includes(d.path)).flatMap((d) => d.files ?? [d.path]),
    ),
  )
  return (
    <Modal
      title={backup ? '存档备份' : '存档位置'}
      close={close}
      subtitle={
        backup
          ? '先退出游戏，勾选要带到备份页的存档，再核对文件。'
          : '点击文件夹打开位置。手动指定的目录只在轻卸中记录。'
      }
      footer={
        <>
          <Button variant="outline" onClick={add}>
            <FolderPlus />
            指定存档目录
          </Button>
          <div className="spacer" />
          {backup ? (
            <Button disabled={!paths.length || paths.length > 300} onClick={() => beginTransfer([], paths)}>
              到备份页
              <ArrowRight />
            </Button>
          ) : (
            <Button onClick={close}>完成</Button>
          )}
        </>
      }
    >
      {!locations.length && <Note>还没找到本机存档。部分游戏首次保存进度后才会创建目录。</Note>}
      {paths.length > 300 && <Note tone="warn">一次最多可选择 300 个位置，请分批备份。</Note>}
      {locations.map((d) => (
        <div className="game-add-row" key={d.path}>
          {backup && (
            <Checkbox
              disabled={!d.available}
              checked={checked.includes(d.path)}
              aria-label={'备份 ' + d.path}
              onCheckedChange={(v) => mark((s) => (v ? [...s, d.path] : s.filter((p) => p !== d.path)))}
            />
          )}
          <button
            type="button"
            className="save-target"
            disabled={!d.available}
            title={d.available ? '打开存档文件夹' : '该目录当前不可用'}
            onClick={() => reveal(d.path)}
          >
            <strong className="row gap-2">
              <FolderOpen size={16} />
              {d.source}
              {!d.available && ' · 暂不可用'}
            </strong>
            <p className="break">{d.path}</p>
            {d.files && <p className="break">{d.files.map(leaf).join('、')}</p>}
          </button>
          <IconButton label={'复制 ' + d.path} onClick={() => copyText(d.path)}>
            <Copy size={16} />
          </IconButton>
          {d.manual && (
            <IconButton label={'移除位置记录 ' + d.path} onClick={() => remove(d.path)}>
              <X size={16} />
            </IconButton>
          )}
        </div>
      ))}
    </Modal>
  )
}

export default function GameDetails({
  game,
  policy,
  reload,
  version,
  profiles,
  edit,
  close,
  manage,
}: {
  game: Game
  policy: ArtPolicy
  reload: () => void
  version: string
  profiles: Profile[]
  edit: GameEdit
  close: () => void
  manage: (target?: Game) => void
}) {
  const [details, setDetails] = useState<Details>()
  const [panel, open] = useState<'saves' | 'backup' | 'profiles' | 'art'>()
  const [label, rename] = useState<string>()
  const [launching, launch] = useState(false)
  const [broken, markBroken] = useState('')
  const enabled = useAZ((s) => s.settings.motion)
  const iconPress = gamePress(enabled, 'icon')
  const actionPress = gamePress(enabled, 'action')
  const rowPress = gamePress(enabled, 'row')
  const title = gameName(game)
  const art = useGameArt(game, version)
  const poster = art && !art.icon && art.src !== broken ? art : null
  // Respect custom covers, including while they are loading. Retry the banner only on failure.
  const hero = useGameArt(game, version, true, !game.prefs.cover || (art !== undefined && !poster))
  const [colors, tint] = useState<CoverTones>(() => defaultTones(gameHue(game.id)))
  const coverStyle = {
    '--tone': colors.hue,
    '--tone2': colors.accent,
    '--cover-accent': `hsl(${colors.hue} ${colors.saturation}% 51%)`,
  } as CSSProperties
  const folders = game.prefs.folders.join('|')
  useEffect(() => {
    let active = true
    safe<Details>({ op: 'gameDetails', id: game.id }).then((next) => {
      if (active) setDetails(next ?? { bytes: game.bytes, locations: [] })
    })
    return () => {
      active = false
    }
  }, [game.id, game.bytes, folders])
  const locations = useMemo(() => saveLocations(details?.locations ?? [], profiles), [details, profiles])
  const first = locations.find((d) => d.available)
  const linked = game.prefs.linked
  const amount = details?.bytes || game.bytes
  const start = async () => {
    if (launching) return
    if (
      game.platform === '本地' &&
      !(await ask(
        '启动本地游戏？',
        <>
          <p>确认这是你信任的游戏程序。</p>
          <p className="break confirm-list">{game.exe}</p>
        </>,
        '启动游戏',
      ))
    )
      return
    launch(true)
    try {
      if (await safe({ op: 'gameLaunch', id: game.id })) toast('已发送游戏启动请求')
    } finally {
      launch(false)
    }
  }
  const choose = async (type: 'folder' | 'cover' | 'me3') => {
    try {
      const path = await pick(type)
      if (!path) return
      const mode = type === 'me3' ? 'link' : type
      if (await edit(game, { mode, flag: true, path }))
        toast(type === 'folder' ? '已记住存档位置' : type === 'cover' ? '已更换本地封面' : '已关联 ME3 配置')
    } catch (e) {
      fail(e)
    }
  }
  const openMods = async () => {
    if (!profiles.length) {
      open('profiles')
      return
    }
    if (await showProfiles([...profiles.map((p) => p.path), ...get().profileFiles], false)) manage(game)
  }
  const saveName = async () => {
    if (await edit(game, { mode: 'name', name: label?.trim() || '' })) rename(undefined)
  }
  return (
    <Modal
      side
      className="game-drawer"
      close={() => {
        if (panel) open(undefined)
        else if (label != null && document.activeElement instanceof HTMLInputElement) rename(undefined)
        else close()
      }}
      title={
        <>
          <span className="game-banner" style={coverStyle} aria-hidden>
            {poster ? (
              <img
                className="game-portrait"
                alt=""
                draggable={false}
                src={poster.src}
                onLoad={(event) => tint(sampleCover(poster, event.currentTarget))}
                onError={() => markBroken(poster.src)}
              />
            ) : (
              <Foil title={title} icon={art?.icon ? art : undefined} tint={tint} banner />
            )}
            {/* Keep the poster under the panorama until the second decode is ready. */}
            {hero && !hero.icon && hero.src !== poster?.src && (
              <img
                key={version}
                className="game-panorama"
                alt=""
                draggable={false}
                decoding="async"
                src={hero.src}
                onLoad={(event) => {
                  event.currentTarget.dataset.ready = ''
                  if (!poster) tint(sampleCover(hero, event.currentTarget))
                }}
              />
            )}
          </span>
          <span className="game-identity">
            <span className="row gap-2">
              <span className="game-title" title={title}>
                {title}
              </span>
              <motion.button
                {...iconPress}
                className="detail-star"
                aria-label={game.prefs.favorite ? '取消收藏' : '收藏游戏'}
                aria-pressed={game.prefs.favorite}
                onClick={() => edit(game, { mode: 'favorite', flag: !game.prefs.favorite })}
              >
                <FavoriteStar size={22} active={game.prefs.favorite} enabled={enabled} />
              </motion.button>
            </span>
            <span className="game-meta">
              {game.platform}
              {amount > 0 ? '　·　' + bytes(amount) : ''}
            </span>
          </span>
          <motion.button
            {...iconPress}
            className="game-image-change"
            aria-label="选择新封面"
            onClick={() => choose('cover')}
          >
            <ImagePlus size={17} />
          </motion.button>
        </>
      }
    >
      <div className="game-actions" style={coverStyle}>
        <Button asChild>
          <motion.button {...actionPress} onClick={start} disabled={launching} aria-busy={launching}>
            {launching ? <LoaderCircle className="spin" /> : <Play fill="currentColor" />}
            启动游戏
          </motion.button>
        </Button>
        <Button variant="outline" asChild>
          <motion.button {...actionPress} onClick={() => reveal(game.location)}>
            <FolderOpen />
            打开目录
          </motion.button>
        </Button>
      </div>
      <div className="game-detail-row game-place">
        <Folder size={19} />
        <div>
          <strong>安装位置</strong>
          <p title={game.location}>{game.location}</p>
        </div>
        <IconButton label="复制安装位置" onClick={() => copyText(game.location)}>
          <Copy size={16} />
        </IconButton>
      </div>
      <div className="game-detail-row">
        <motion.button {...rowPress} aria-label="更换封面" onClick={() => choose('cover')}>
          <ImagePlus size={19} />
          更换封面
          <span className="spacer" />
          {art && (
            <small className="art-resolution" title={art.source}>
              {art.width} × {art.height}
            </small>
          )}
        </motion.button>
        <motion.button {...actionPress} className="art-search-link" onClick={() => open('art')}>
          <Globe2 size={16} />
          {policy.mode === 'local' ? '本地选项' : '在线选图'}
        </motion.button>
        {game.prefs.cover && (
          <IconButton label="恢复默认封面" onClick={() => edit(game, { mode: 'cover', path: '' })}>
            <RotateCcw size={16} />
          </IconButton>
        )}
      </div>
      <div className="game-detail-row">
        {label == null ? (
          <motion.button {...rowPress} onClick={() => rename(title)}>
            <Pencil size={18} />
            编辑名称
            <span className="spacer" />
            <ChevronRight size={17} />
          </motion.button>
        ) : (
          <form
            className="row gap-1 w-full"
            onSubmit={(e) => {
              e.preventDefault()
              void saveName()
            }}
          >
            <Input
              autoFocus
              placeholder={game.title}
              value={label}
              maxLength={100}
              aria-label="游戏显示名"
              onChange={(e) => rename(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') {
                  e.preventDefault()
                  e.stopPropagation()
                  rename(undefined)
                }
              }}
            />
            <IconButton label="保存名称" type="submit">
              <Check size={18} />
            </IconButton>
            <IconButton label="取消编辑" onClick={() => rename(undefined)}>
              <X size={17} />
            </IconButton>
          </form>
        )}
      </div>
      <h3>MOD 与存档</h3>
      <div className="game-detail-row">
        <motion.button {...rowPress} aria-label="MOD 管理" onClick={openMods}>
          <Puzzle size={19} />
          MOD 管理
          <span className="spacer" />
          {!!profiles.length && <small>{profiles.length} 份 ME3 配置</small>}
          <ChevronRight size={17} />
        </motion.button>
        <IconButton label="关联 ME3 配置" onClick={() => open('profiles')}>
          <Link2 size={17} />
        </IconButton>
      </div>
      <div className="game-detail-row game-place">
        <Save size={19} />
        <motion.button
          {...rowPress}
          className="save-place"
          onClick={() => (first ? reveal(first.path) : open('saves'))}
          title={first ? '打开 ' + first.path : '指定存档目录'}
        >
          <strong>存档位置{locations.length > 1 && <small> · 共 {locations.length} 处</small>}</strong>
          <p title={first?.path}>{first?.path ?? (!details ? '正在查找…' : '暂未找到，点击指定存档目录')}</p>
        </motion.button>
        {first && (
          <IconButton label="复制存档位置" onClick={() => copyText(first.path)}>
            <Copy size={16} />
          </IconButton>
        )}
        <IconButton label="管理存档位置" onClick={() => open('saves')}>
          <Ellipsis size={18} />
        </IconButton>
      </div>
      <div className="game-detail-row">
        <motion.button {...rowPress} onClick={() => open('backup')}>
          <ShieldCheck size={19} />
          存档备份
          <span className="spacer" />
          <ChevronRight size={17} />
        </motion.button>
      </div>
      <motion.button
        {...rowPress}
        className="game-hide"
        onClick={async () => {
          if (await edit(game, { mode: 'hidden', flag: true })) {
            close()
            toast('已隐藏，可从扫描游戏旁的菜单恢复显示')
          }
        }}
      >
        <EyeOff size={17} />
        从游戏库隐藏
      </motion.button>
      <AnimatePresence>
        {panel === 'art' && (
          <ArtPicker
            key="art"
            game={game}
            policy={policy}
            reload={reload}
            edit={edit}
            close={() => open(undefined)}
          />
        )}
        {(panel === 'saves' || panel === 'backup') && (
          <LocationPicker
            key={panel}
            locations={locations}
            backup={panel === 'backup'}
            close={() => open(undefined)}
            add={() => choose('folder')}
            remove={(path) => edit(game, { mode: 'folder', path, flag: false })}
          />
        )}
        {panel === 'profiles' && (
          <Modal
            key="profiles"
            title="关联 ME3 配置"
            subtitle="按游戏标识或安装位置自动匹配，其他配置可手动关联。"
            close={() => open(undefined)}
            footer={
              <>
                <Button variant="outline" onClick={() => choose('me3')}>
                  <Plus />
                  关联 .me3 文件
                </Button>
                <Button variant="ghost" onClick={() => manage()}>
                  全部 MOD
                </Button>
                <Button onClick={() => open(undefined)}>完成</Button>
              </>
            }
          >
            {!profiles.length && !linked.length && <Note>还没有关联配置，添加后即可在这款游戏下查看。</Note>}
            {Array.from(new Set([...profiles.map((p) => p.path), ...linked])).map((path) => (
              <div className="game-add-row" key={path}>
                <div className="grow min-w-0">
                  <strong>{leaf(path)}</strong>
                  <p className="break muted">{path}</p>
                </div>
                {linked.some((s) => pathKey(path) === pathKey(s)) ? (
                  <IconButton
                    label={'解除关联 ' + leaf(path)}
                    onClick={() => edit(game, { mode: 'link', path, flag: false })}
                  >
                    <Link2Off size={17} />
                  </IconButton>
                ) : (
                  <small>自动匹配</small>
                )}
              </div>
            ))}
          </Modal>
        )}
      </AnimatePresence>
    </Modal>
  )
}
