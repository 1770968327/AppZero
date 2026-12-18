import { describe, expect, it } from 'vitest'
import { coverTones, defaultFrame, frameOptions } from '@/lib/gameFrame'

describe('game frame preferences and artwork', () => {
  it('defaults to automatic colour without losing tilt or shimmer', () => {
    expect(frameOptions()).toEqual({ mode: 'auto', strength: 60, ambient: true, tilt: true, shimmer: true })
    expect(frameOptions({ mode: 'gold', strength: 150, ambient: false })).toEqual({
      ...defaultFrame,
      mode: 'gold',
      strength: 100,
      ambient: false,
    })
    expect(frameOptions({ mode: 'classic', strength: -1, shimmer: false, tilt: false })).toEqual({
      ...defaultFrame,
      mode: 'classic',
      strength: 0,
      shimmer: false,
      tilt: false,
    })
    expect(frameOptions({ strength: NaN })).toEqual(defaultFrame)
  })
  it('uses the visible icon colours while ignoring transparent pixels and the white edge', () => {
    const tones = coverTones(
      new Uint8ClampedArray([
        255, 0, 0, 0, 255, 0, 0, 100, 255, 255, 255, 255, 0, 0, 230, 255, 0, 0, 230, 255, 255, 215, 0, 255,
      ]),
    )
    expect(tones.hue).toBe(240)
    expect(tones.accent).toBe(50)
    expect(tones.saturation).toBeLessThan(100)
  })
  it('uses silver for grayscale covers and darkens saturated hue shifts into a matching family', () => {
    for (const g of [0, 127, 255]) {
      expect(coverTones(new Uint8ClampedArray([g, g, g, 255])).saturation).toBeLessThan(16)
    }
    const c = coverTones(new Uint8ClampedArray([15, 68, 15, 255]))
    expect(c.hue).toBe(120)
    expect(Math.abs(c.accent - c.hue)).toBeLessThanOrEqual(20)
  })
})
