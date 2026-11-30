import { useEffect, useState, type ReactNode } from 'react'
import { ApiError } from '../api'

export interface ReadProps<T> {
  load: (signal: AbortSignal) => Promise<T>
  onExpired: () => void
  children: (value: T) => ReactNode
}

type State<T> = { phase: 'loading' | 'failed' | 'missing' } | { phase: 'ready'; value: T }

interface Labels {
  loading: string
  missing: string
  failed: string
  retry: string
}

export function ReadResult<T>({ labels, load, onExpired, children }: ReadProps<T> & { labels: Labels }) {
  const [state, setState] = useState<State<T>>({ phase: 'loading' })
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    const controller = new AbortController()
    async function open() {
      try {
        const value = await load(controller.signal)
        if (!controller.signal.aborted) setState({ phase: 'ready', value })
      } catch (failure) {
        if (controller.signal.aborted) return
        const code = failure instanceof ApiError ? failure.status : 0
        if (code === 401) onExpired()
        else setState({ phase: code === 404 ? 'missing' : 'failed' })
      }
    }
    void open()
    return () => controller.abort()
  }, [attempt, load, onExpired])

  if (state.phase === 'ready') return children(state.value)
  if (state.phase === 'loading') return <p role="status">{labels.loading}</p>
  return (
    <>
      <p className="error" role="alert">{state.phase === 'missing' ? labels.missing : labels.failed}</p>
      <button className="secondary" onClick={() => { setState({ phase: 'loading' }); setAttempt(n => n + 1) }}>
        {labels.retry}
      </button>
    </>
  )
}
