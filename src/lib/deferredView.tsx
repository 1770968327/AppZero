import { useEffect, useState, type ComponentType, type ReactNode } from 'react'
import { fail } from './state'

// Loading a bundled view never mounts it or starts its data requests. Publish
// the component as soon as it resolves, even when a different Suspense boundary
// just rendered a fallback. A failed background import can be retried on use.
export function deferredView<P extends object>(
  load: () => Promise<ComponentType<P>>,
  pending: ReactNode = null,
) {
  let ready: ComponentType<P> | undefined
  let loading: ReturnType<typeof load> | undefined
  const start = () =>
    (loading ??= load().then(
      (component) => (ready = component),
      (error) => {
        loading = undefined
        throw error
      },
    ))

  function View(props: P) {
    const [Screen, show] = useState(() => ready)
    useEffect(() => {
      if (Screen) return
      let active = true
      start().then(
        (component) => active && show(() => component),
        (error) => active && fail(error),
      )
      return () => {
        active = false
      }
    }, [Screen])
    return Screen ? <Screen {...props} /> : pending
  }
  View.preload = () => {
    if (!loading) void start().catch(() => {})
  }
  return View
}
