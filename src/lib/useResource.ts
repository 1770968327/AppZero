import { useEffect, useState } from 'react'
import { safe, useAZ } from './state'

/** A new selection or native write invalidates the previous response. */
export function useResource<T>(op: string, mode?: string, extra?: string) {
  const revision = useAZ((s) => s.revision)
  const [tick, setTick] = useState(0)
  const [state, update] = useState<{ rows: T[]; loading: boolean; failed: boolean }>({
    rows: [],
    loading: true,
    failed: false,
  })
  useEffect(() => {
    let active = true
    update({ rows: [], loading: true, failed: false })
    safe<T[]>({ op, mode, extra }).then((items) => {
      if (active) update({ rows: items || [], loading: false, failed: items === undefined })
    })
    return () => {
      active = false
    }
  }, [op, mode, extra, revision, tick])
  return { ...state, reload: () => setTick((prev) => prev + 1) }
}
