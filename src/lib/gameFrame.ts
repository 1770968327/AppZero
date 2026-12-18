import { palette, type Art } from './games'

export type GameFrame = {
  mode: 'auto' | 'classic' | 'gold'
  strength: number
  ambient: boolean
  shimmer: boolean
  tilt: boolean
}
export const defaultFrame: GameFrame = {
  mode: 'auto',
  strength: 60,
  ambient: true,
  shimmer: true,
  tilt: true,
}
const frameKey = 'appzero:games:frame'

export function frameOptions(v?: Partial<GameFrame> | null): GameFrame {
  return {
    mode: v?.mode === 'classic' || v?.mode === 'gold' ? v.mode : 'auto',
    strength:
      typeof v?.strength === 'number' && Number.isFinite(v.strength)
        ? Math.min(100, Math.max(0, Math.round(v.strength)))
        : defaultFrame.strength,
    ambient: v?.ambient !== false,
    shimmer: v?.shimmer !== false,
    tilt: v?.tilt !== false,
  }
}

export function readFrame(): GameFrame {
  try {
    return frameOptions(JSON.parse(localStorage.getItem(frameKey) ?? 'null'))
  } catch {
    return defaultFrame
  }
}

export function saveFrame(frame: GameFrame) {
  try {
    localStorage.setItem(frameKey, JSON.stringify(frameOptions(frame)))
    return true
  } catch {
    return false
  }
}

export type CoverTones = { hue: number; accent: number; saturation: number }
export function defaultTones(hue: number): CoverTones {
  return { hue, accent: (hue + 40) % 360, saturation: 80 }
}

// Sample the original, never the blurred extension, glass, or icon backing.
// Use a low-chroma silver frame when the artwork is essentially monochrome.
export function coverTones(pixels: Uint8ClampedArray): CoverTones {
  let visible = 0,
    colorful = 0,
    chroma = 0
  for (let i = 0; i < pixels.length; i += 4) {
    if (pixels[i + 3] < 180) continue
    visible++
    const r = pixels[i],
      g = pixels[i + 1],
      b = pixels[i + 2]
    const value = Math.max(r, g, b)
    const range = value - Math.min(r, g, b)
    if (value < 44 || range < 24) continue
    colorful++
    chroma += range / value
  }
  if (!colorful || colorful < visible * 0.025) return { hue: 212, accent: 229, saturation: 10 }
  const [hue, accent] = palette(pixels, 210)
  const saturation = Math.round(Math.min(93, 51 + (55 * chroma) / colorful))
  return { hue, accent, saturation }
}

// Art objects belong to the existing bounded cover cache. New images get a new
// object, while scrolling, opening the preview and swapping themes reuse tones.
const samples = new WeakMap<Art, CoverTones>()
export function sampleCover(art: Art, image: HTMLImageElement): CoverTones {
  const cached = samples.get(art)
  if (cached) return cached
  const canvas = document.createElement('canvas')
  canvas.width = 40
  canvas.height = art.icon ? 40 : art.layout === 'wide' ? 24 : 56
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) return defaultTones(210)
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height)
  const colors = coverTones(ctx.getImageData(0, 0, canvas.width, canvas.height).data)
  samples.set(art, colors)
  return colors
}
