// Keep the spring's velocity across leave/re-entry. Only moving cards request
// frames. Short integration steps keep the response consistent on slower GPUs.
function spring() {
  let position = 0
  let velocity = 0
  return {
    get value() {
      return position
    },
    step(target: number, dt: number, stiffness: number, damping: number) {
      velocity += ((target - position) * stiffness - velocity * damping) * dt
      position += velocity * dt
      if (Math.abs(position - target) < 0.0004 && Math.abs(velocity) < 0.006) {
        velocity = 0
        position = target
      }
    },
    resting(target: number) {
      return position === target && velocity === 0
    },
  }
}

const clamp = (n: number) => Math.max(-1, Math.min(1, n))

export function trackCard(tile: HTMLDivElement) {
  const face = tile.querySelector<HTMLElement>('.game-face')!
  const x = spring(),
    y = spring(),
    lift = spring()
  let aimX = 0,
    aimY = 0,
    raised = false
  let pointer: PointerEvent | undefined
  let frame = 0,
    last = 0

  function clear() {
    tile.removeAttribute('data-tilting')
    for (const key of ['--gx', '--gy', '--lifted']) face.style.removeProperty(key)
  }
  function tick(now: number) {
    frame = 0
    // Don't fast-forward through the entrance after a missed compositor frame.
    let dt = Math.min(1 / 50, Math.max(0, (now - last) / 1000))
    last = now
    if (pointer) {
      // Read the stationary tile once per frame, even on high-polling mice.
      // Exclude the caption and the projected corners from the input range.
      const rect = tile.getBoundingClientRect()
      aimX = clamp((2 * (pointer.clientX - rect.left)) / rect.width - 1)
      aimY = clamp((2 * (pointer.clientY - rect.top)) / face.offsetHeight - 1)
      pointer = undefined
    }
    const height = raised ? 1 : 0
    const stiffness = raised ? 1450 : 250
    const damping = raised ? 62 : 23
    while (dt > 0) {
      const h = Math.min(dt, 1 / 120)
      lift.step(height, h, raised ? 270 : 215, raised ? 27 : 21)
      // Ease into the first tilt as the card rises. Once aloft the faster
      // tracking spring can follow the pointer without a second easing delay.
      const reach = Math.max(0, clamp(lift.value))
      x.step(aimX * reach, h, stiffness, damping)
      y.step(aimY * reach, h, stiffness, damping)
      dt -= h
    }
    const settled = x.resting(aimX) && y.resting(aimY) && lift.resting(height)
    if (settled && !raised) {
      clear()
      return
    }
    face.style.setProperty('--gx', clamp(x.value).toFixed(5))
    face.style.setProperty('--gy', clamp(y.value).toFixed(5))
    face.style.setProperty('--lifted', lift.value.toFixed(5))
    if (!settled) frame = requestAnimationFrame(tick)
  }
  function wake() {
    if (frame) return
    last = performance.now()
    frame = requestAnimationFrame(tick)
  }
  function move(e: PointerEvent) {
    if (e.pointerType === 'touch') return
    pointer = e
    if (!raised) {
      raised = true
      tile.setAttribute('data-tilting', '')
    }
    wake()
  }
  function release() {
    if (!raised) return
    raised = false
    pointer = undefined
    aimX = aimY = 0
    wake()
  }
  tile.addEventListener('pointerenter', move)
  tile.addEventListener('pointermove', move)
  tile.addEventListener('pointerleave', release)
  tile.addEventListener('pointercancel', release)
  window.addEventListener('blur', release)
  return () => {
    cancelAnimationFrame(frame)
    tile.removeEventListener('pointerenter', move)
    tile.removeEventListener('pointermove', move)
    tile.removeEventListener('pointerleave', release)
    tile.removeEventListener('pointercancel', release)
    window.removeEventListener('blur', release)
    clear()
  }
}
