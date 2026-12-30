import type { Profile, RequestParams } from './types'
import { leaf } from './utils'

export interface Game {
  id: string
  title: string
  platform: 'Steam' | 'Epic' | '本地'
  location: string
  exe: string
  bytes: number
  lastPlayed: number
  artId?: number | null
  prefs: {
    name: string
    favorite: boolean
    hidden: boolean
    cover: boolean
    folders: string[]
    linked: string[]
  }
}
export type GameEdit = (
  game: Game,
  patch: Pick<RequestParams, 'mode' | 'flag' | 'name' | 'path'>,
) => Promise<Game | undefined>
export type Art = {
  src: string
  cacheTag?: string
  width: number
  height: number
  icon: boolean
  layout: 'poster' | 'wide' | 'icon'
  source: string
}
export type ArtPolicy = { mode: 'local' | 'steam' | 'auto'; grid: boolean; igdb: boolean }
export type FillStatus = 'local' | 'cached' | 'updated' | 'skipped' | 'missing'
export type SaveLocation = {
  path: string
  source: string
  manual: boolean
  available: boolean
  files?: string[]
}

export const gameName = (g: Game) => g.prefs.name || g.title
export const pathKey = (s: string) => s.toLowerCase().replaceAll('/', '\\').replace(/\\+$/, '')
const normalized = (s: string) => s.toLowerCase().replace(/[^\p{Letter}\p{Number}]/gu, '')
const supported: Record<string, string[]> = {
  'steam-1245620': ['eldenring'],
  'steam-2622380': ['nightreign', 'eldenringnightreign'],
  'steam-374320': ['darksouls3', 'darksoulsiii'],
  'steam-814380': ['sekiro'],
  'steam-1888160': ['armoredcore6', 'armoredcorevi'],
  'steam-335300': ['darksouls2', 'darksoulsii', 'darksouls2sotfs'],
  'steam-570940': ['darksoulsremastered'],
}
export function profilesFor(game: Game, profiles: Profile[]) {
  if (!profiles.length) return []
  const names = new Set([
    ...(supported[game.id] ?? []),
    ...[game.title, leaf(game.exe).replace(/\.exe$/i, ''), leaf(game.location)]
      .map(normalized)
      .filter(
        (n) => n.length >= 3 && !['game', 'bin', 'main', 'win64', 'launcher', 'start', 'games'].includes(n),
      ),
  ])
  const folder = pathKey(game.location) + '\\'
  const linked = new Set(game.prefs.linked.map(pathKey))
  return profiles.filter(
    (p) =>
      linked.has(pathKey(p.path)) ||
      pathKey(p.path).startsWith(folder) ||
      (!p.error && p.game.split('/').some((id) => names.has(normalized(id)))),
  )
}

// Each ME3 save is a file. Open its parent directory, but only pass the
// referenced files to backup, never the entire MOD directory.
export function saveLocations(dirs: SaveLocation[], profiles: Profile[]) {
  const result = new Map(dirs.map((d) => [pathKey(d.path), { ...d }]))
  for (const file of profiles.flatMap((p) => p.saves)) {
    const path = file.replace(/[\\/][^\\/]+$/, '')
    const key = pathKey(path)
    if (!path || path === file) continue
    if (!result.has(key))
      result.set(key, { path, source: 'ME3 存档', available: true, manual: false, files: [] })
    const files = result.get(key)?.files
    if (files && !files.some((p) => pathKey(p) === pathKey(file))) files.push(file)
  }
  return [...result.values()]
}

export function gameHue(id: string) {
  let hash = 0
  for (const ch of id) hash = (Math.imul(31, hash) + ch.charCodeAt(0)) | 0
  return [152, 198, 253, 18, 326, 39, 179, 279, 343, 215][Math.abs(hash) % 10]
}

// Use saturated regions rather than a muddy average across the full poster.
// Secondary colours from another hue band illuminate the opposite rim.
export function palette(data: Uint8ClampedArray, fallback: number) {
  const bins = Array<number>(36).fill(0)
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b, a] = [data[i], data[i + 1], data[i + 2], data[i + 3]]
    const max = Math.max(r, g, b),
      d = max - Math.min(r, g, b)
    if (a < 180 || max < 44 || d < 24) continue
    const h = max === r ? (g - b) / d : max === g ? 2 + (b - r) / d : 4 + (r - g) / d
    const bucket = Math.round((h + 6) * 6) % bins.length
    bins[bucket] += Math.sqrt(d) * (max + 32)
  }
  const weights = bins.map(
    (v, i) => v * 2 + bins[(i + bins.length - 1) % bins.length] + bins[(i + 1) % bins.length],
  )
  const high = Math.max(...weights)
  if (!high) return [fallback, (fallback + 46) % 360]
  const first = weights.indexOf(high)
  const other = weights.map((v, i) => {
    const distance = Math.min(Math.abs(i - first), bins.length - Math.abs(i - first))
    return distance < 5 ? 0 : v * Math.sqrt(distance / 9)
  })
  const hue = first * 10
  const peak = Math.max(...other)
  // A single-colour cover gets a nearby tint, not an unrelated rainbow.
  const second =
    peak > high * 0.1 ? other.indexOf(peak) * 10 : (hue + (hue >= 180 && hue < 270 ? 342 : 18)) % 360
  return [hue, second]
}
