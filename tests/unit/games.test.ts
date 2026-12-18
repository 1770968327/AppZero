import { describe, expect, it } from 'vitest'
import { palette, profilesFor, saveLocations, type Game, type SaveLocation } from '@/lib/games'
import type { Profile } from '@/lib/types'

const game = {
  id: 'steam-1245620',
  title: '艾尔登法环',
  exe: 'D:\\Games\\Elden Ring\\Game\\start.exe',
  location: 'D:\\Games\\Elden Ring',
  prefs: { name: '改名后', linked: ['C:\\MyMods\\Local.me3'] },
} as Game
const profile = (path: string, id: string, saves: string[] = []) =>
  ({ path, game: id, error: '', saves }) as Profile

describe('local game gallery', () => {
  it('links by game ID, folder boundary or explicit link without guessing from titles', () => {
    const rows = [
      profile('C:\\Mods\\A.me3', 'sekiro / eldenring'),
      profile('D:\\Games\\Elden Ring\\B.me3', ''),
      profile('c:/MYMODS/Local.me3', ''),
      profile('D:\\Games\\Elden Ring Nightreign\\C.me3', 'nightreign'),
      profile('D:\\Mods\\eldenring.me3', 'start'),
    ]
    expect(profilesFor(game, rows)).toEqual(rows.slice(0, 3))
  })
  it('preserves distinct ME3 save files in a shared folder and deduplicates paths', () => {
    const rows = [
      profile('', '', 'D:\\Mods\\A.sl2|D:\\Mods\\B.sl2'.split('|')),
      profile('', '', ['d:/mods/a.sl2']),
    ]
    const locations = saveLocations([], rows)
    expect(locations).toEqual([
      {
        path: 'D:\\Mods',
        source: 'ME3 存档',
        available: true,
        manual: false,
        files: ['D:\\Mods\\A.sl2', 'D:\\Mods\\B.sl2'],
      },
    ])
    const custom: SaveLocation = { path: 'd:\\MODS', source: '手动指定', available: true, manual: true }
    expect(saveLocations([custom], rows)).toEqual([custom])
  })
  it('gets colour from the poster, skipping transparent and grey pixels', () => {
    expect(
      palette(new Uint8ClampedArray([240, 240, 240, 255, 255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 235, 255]), 35),
    ).toEqual([120, 240])
    expect(palette(new Uint8ClampedArray([0, 0, 0, 255]), 155)).toEqual([155, 201])
  })
})
