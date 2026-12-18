import { scenario } from '../support/browser.mjs'
await scenario(
  'video-layout',
  async ({ p, settle }) => {
    await settle()
    await p.getByRole('button', { name: '视频管理', exact: true }).click()
    await p.getByRole('button', { name: '智能扫描' }).waitFor()
    await settle()
    const heights = [480, 493, 514, 606, 607, 681, 694, 695, 720, 721, 764, 820, 821, 884]
    let n = 0,
      failed = {}
    for (const width of [850, 944, 981, 1071, 1101, 1192, 1600]) {
      for (const height of heights) {
        await p.setViewportSize({ width, height })
        const samples = await p.evaluate(() => {
          const root = document.documentElement,
            nav = document.querySelector('nav')
          let issues = []
          for (let size = 12; size <= 18; size++) {
            root.style.setProperty('--az-scale', String(size / 14))
            root.classList.toggle('large-text', size >= 16)
            root.classList.toggle('xl-text', size >= 17)
            root.dataset.size = String(size)
            const list = nav.firstElementChild
            const elements = document.querySelectorAll(
              '.nav-btn,.logo-brand,.sidebar,.nav-list,.nav-btn > span,.library-bar,.tabs,.tab-list,.library-grid,.vm-bar,.vm-grid,.vm-foot,.vm-fields,.vm-start,.column-label,.heading-actions',
            )
            for (const el of elements) {
              if (el.scrollWidth > el.clientWidth)
                issues.push([el.classList[0] || 'span', 'X', size, el.scrollWidth - el.clientWidth])
            }
            if (
              list.lastElementChild.getBoundingClientRect().bottom >
              nav.getBoundingClientRect().bottom + 0.5
            )
              issues.push(['last', 'Y', size, 1])
            if (nav.scrollHeight > nav.clientHeight)
              issues.push(['nav', 'Y', size, nav.scrollHeight - nav.clientHeight])
            const word = document.querySelector('.brand-word').getBoundingClientRect()
            const headingGap = list.firstElementChild.getBoundingClientRect().top - word.bottom
            const minGap = innerHeight > 720 ? 20 : 10
            if (headingGap < minGap) issues.push(['brand-gap', 'Y', size, minGap - headingGap])
            const version = document.querySelector('.side-base .version').getBoundingClientRect()
            const label = document.querySelector('.side-base .nav-btn > span').getBoundingClientRect()
            if (!version.width || version.left < label.right + 3)
              issues.push(['version-gap', 'X', size, label.right + 3 - version.left])
            for (const el of document.querySelectorAll('.nav-btn > span:not(.live-dot)')) {
              const { right } = el.getBoundingClientRect()
              const button = el.closest('button').getBoundingClientRect()
              if (right > button.right + 0.5) issues.push(['txt', 'right', size, right - button.right])
            }
          }
          return issues
        })
        n += 7
        for (const [name, direction, size, extra] of samples) {
          let key = [name, direction, width].join('-')
          let f = (failed[key] ??= { sizes: [], heights: [], max: 0 })
          if (!f.sizes.includes(size)) f.sizes.push(size)
          if (!f.heights.includes(height)) f.heights.push(height)
          f.max = Math.max(extra, f.max)
        }
      }
    }
    console.log(n, JSON.stringify(failed))
    if (Object.keys(failed).length) throw Error('layout')
  },
  { nativeScrollbars: true },
)
