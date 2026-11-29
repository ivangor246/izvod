import { useEffect, useState, type ReactNode } from 'react'
import { ApiError, type Channel } from '../api'
import type { Messages } from '../copy'
import { EditorDialog } from '../components/EditorDialog'

export interface SettingsEditorProps {
  channel: Channel
  t: Messages
  onClose: () => void
  onExpired: () => void
  onSaved: () => void
}

type State<T> = { phase: 'loading' | 'failed' | 'uncertain' | 'conflict' } | { phase: 'ready'; value: T }

export type SaveSettings = (write: () => Promise<Response>) => Promise<void>

interface Props<T> extends SettingsEditorProps {
  title: string
  load: (id: number, signal: AbortSignal) => Promise<T>
  rejection: string | ((status: number) => string | undefined)
  children: (value: T, save: SaveSettings, saving: boolean) => ReactNode
}

export function SettingsDialog<T>(props: Props<T>) {
  const { channel, title, load, rejection, t, onClose, onExpired, onSaved, children } = props
  const [state, setState] = useState<State<T>>({ phase: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [saving, setSaving] = useState(false)
  const [rejected, setRejected] = useState<string>()

  useEffect(() => {
    const controller = new AbortController()
    async function open() {
      try {
        const value = await load(channel.id, controller.signal)
        if (!controller.signal.aborted) setState({ phase: 'ready', value })
      } catch (failure) {
        if (controller.signal.aborted) return
        if (failure instanceof ApiError && failure.status === 401) onExpired()
        else setState({ phase: 'failed' })
      }
    }
    void open()
    return () => controller.abort()
  }, [channel.id, load, onExpired, attempt])

  async function save(write: () => Promise<Response>) {
    if (saving) return
    setSaving(true)
    setRejected(undefined)
    try {
      await write()
      onSaved()
    } catch (failure) {
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) return onExpired()
      if (status === 409) return setState({ phase: 'conflict' })
      const message = typeof rejection === 'function' ? rejection(status) :
        [413, 422].includes(status) ? rejection : undefined
      if (message) setRejected(message)
      else setState({ phase: 'uncertain' })
    } finally {
      setSaving(false)
    }
  }

  function reload() {
    setState({ phase: 'loading' })
    setAttempt(value => value + 1)
  }

  return (
    <EditorDialog title={`${title} · ${channel.name}`} busy={saving} onClose={onClose}>
      {state.phase === 'ready' ? (
        <div onInput={() => setRejected(undefined)}>
          {rejected && <p role="alert" className="error">{rejected}</p>}
          {children(state.value, save, saving)}
        </div>
      ) : (
        <>
          {state.phase === 'loading' ? <p role="status">{t.loadingSettings}</p> :
            <p role="alert" className="error">
              {state.phase === 'failed' ? t.loadSettingsFailed :
                state.phase === 'conflict' ? t.settingsChanged : t.uncertainSettings}
            </p>}
          <div className="editor-actions">
            <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
            {state.phase !== 'loading' && <button className="primary" onClick={reload}>
              {state.phase === 'failed' ? t.retry : t.checkSettings}
            </button>}
          </div>
        </>
      )}
    </EditorDialog>
  )
}
