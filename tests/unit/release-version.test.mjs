import { describe, expect, it } from 'vitest'
import { releaseVersion } from '../../tools/release-version.mjs'

describe('production version selection', () => {
  const last = { version: '0.11.9', digest: 'previous' }

  it('preserves the version of identical inputs, including the initial publication', () => {
    expect(releaseVersion('0.11.9', 'previous', null)).toBe('0.11.9')
    expect(releaseVersion('0.11.9', 'previous', last)).toBe('0.11.9')
  })
  it('increments changed releases once, even if a build is retried', () => {
    const next = releaseVersion('0.11.9', 'changed', last)
    expect(next).toBe('0.11.10')
    expect(releaseVersion(next, 'changed again', last)).toBe(next)
  })
  it('respects explicit feature releases and rejects invalid or older versions', () => {
    expect(releaseVersion('0.12.0', 'changed', last)).toBe('0.12.0')
    for (const v of ['0.11.8', '0.11', '0.11.09', '0.12.0-beta', '0.11.65536']) {
      expect(() => releaseVersion(v, 'changed', last)).toThrow()
    }
  })
})
