import { useEffect, useState, type ReactNode } from 'react'
import { ApiError, type Channel } from '../api'
import type { Messages } from '../copy'
import { EditorDialog } from './EditorDialog'

export interface SettingsEditorProps {
  channel: Channel
  t: Messages
  onClose: () => void
  onExpired: () => void
  onSaved: () => void
}

type State<T> = { phase: 'loading' | 'failed' | 'uncertain' } | { phase: 'ready'; value: T }

export type SaveSettings = (write: () => Promise<Response>) => Promise<void>

interface Props<T> extends SettingsEditorProps {
  title: string
  load: (id: number, signal: AbortSignal) => Promise<T>
  rejection: string
  children: (value: T, save: SaveSettings, saving: boolean) => ReactNode
}

export function SettingsDialog<T>(props: Props<T>) {
  const { channel, title, load, rejection, t, onClose, onExpired, onSaved, children } = props
  const [state, setState] = useState<State<T>>({ phase: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [saving, setSaving] = useState(false)
  const [rejected, setRejected] = useState(false)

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
    setRejected(false)
    try {
      await write()
      onSaved()
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 401) onExpired()
      else if (failure instanceof ApiError && [413, 422].includes(failure.status)) setRejected(true)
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
        <div onInput={() => setRejected(false)}>
          {rejected && <p role="alert" className="error">{rejection}</p>}
          {children(state.value, save, saving)}
        </div>
      ) : (
        <>
          {state.phase === 'loading' ? <p role="status">{t.loadingSettings}</p> :
            <p role="alert" className="error">
              {state.phase === 'uncertain' ? t.uncertainSettings : t.loadSettingsFailed}
            </p>}
          <div className="editor-actions">
            <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
            {state.phase !== 'loading' && <button className="primary" onClick={reload}>
              {state.phase === 'uncertain' ? t.checkSettings : t.retry}
            </button>}
          </div>
        </>
      )}
    </EditorDialog>
  )
}
