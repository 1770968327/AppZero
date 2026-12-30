import './mirrorTheme.css'

type Reveal = { cancel: () => void; transition: ViewTransition }
let active: Reveal | undefined

// A second input can arrive before Chromium runs the first update callback.
export function finishThemeChange() {
  active?.cancel()
}

// Capture once in the WebView compositor. Never clone forms, video or dialog DOM.
export function withMirrorTheme(update: () => void, origin?: Element | null) {
  const root = document.documentElement
  const media = matchMedia('(prefers-reduced-motion: reduce)')
  finishThemeChange()
  if (
    !document.startViewTransition ||
    media.matches ||
    root.classList.contains('motion-off') ||
    document.hidden
  ) {
    update()
    return
  }

  const bounds = origin?.getBoundingClientRect()
  const center = bounds ? (bounds.left + bounds.width / 2) / Math.max(innerWidth, 1) : 0.5
  root.style.setProperty('--mirror-origin', Math.max(22, Math.min(78, center * 100)) + 'vw')
  root.dataset.appMirror = 'capturing'
  const facets = ['left', 'right'].map((side) => {
    const beam = document.createElement('div')
    beam.setAttribute('aria-hidden', 'true')
    beam.className = 'az-facet az-facet-' + side
    return beam
  })
  let applied = false
  const apply = () => {
    if (applied) return
    applied = true
    update()
    document.body.append(...facets)
  }
  const reset = () => {
    document.removeEventListener('visibilitychange', finishThemeChange)
    media.removeEventListener('change', finishThemeChange)
    delete root.dataset.appMirror
    root.style.removeProperty('--mirror-origin')
    facets.forEach((beam) => beam.remove())
    active = undefined
  }
  try {
    const transition = document.startViewTransition(apply)
    active = {
      transition,
      cancel() {
        transition.skipTransition()
        apply()
        reset()
      },
    }
    document.addEventListener('visibilitychange', finishThemeChange)
    media.addEventListener('change', finishThemeChange)
    // A second click, resize or minimize may cancel snapshotting. The theme still commits.
    transition.ready.then(
      () => {
        if (active?.transition === transition) root.dataset.appMirror = 'running'
      },
      () => {},
    )
    const finish = () => {
      if (active?.transition === transition) reset()
    }
    transition.finished.then(finish, finish)
  } catch {
    apply()
    reset()
  }
}
