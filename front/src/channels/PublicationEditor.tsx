import { useEffect, useState, type FormEvent } from 'react'
import { ApiError, publicationSettings, savePublicationSettings, type Channel, type PublicationSettings } from '../api'
import type { Messages } from '../copy'
import { EditorDialog } from './EditorDialog'
import { trimChannelField } from './fields'

interface Props {
  channel: Channel
  t: Messages
  onClose: () => void
  onExpired: () => void
  onSaved: () => void
}

type LoadState = { phase: 'loading' | 'failed' | 'uncertain' } | { phase: 'ready'; settings: PublicationSettings }
type FieldError = 'invalidLanguage' | 'invalidStyle' | 'invalidLimit' | 'rejectedSettings'

export function PublicationEditor({ channel, t, onClose, onExpired, onSaved }: Props) {
  const [state, setState] = useState<LoadState>({ phase: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<FieldError | null>(null)

  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const settings = await publicationSettings(channel.id, controller.signal)
        if (!controller.signal.aborted) setState({ phase: 'ready', settings })
      } catch (failure) {
        if (controller.signal.aborted) return
        if (failure instanceof ApiError && failure.status === 401) onExpired()
        else setState({ phase: 'failed' })
      }
    }
    void load()
    return () => controller.abort()
  }, [channel.id, onExpired, attempt])

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (state.phase !== 'ready' || saving) return
    const form = event.currentTarget
    const fields = new FormData(form)
    const language = trimChannelField(String(fields.get('language')))
    const style = trimChannelField(String(fields.get('style')))
    const limit = Number(fields.get('limit'))
    const automatic = fields.has('automatic')

    function reject(field: string, error: FieldError) {
      setError(error)
      const input = form.elements.namedItem(field)
      if (input instanceof HTMLElement) input.focus()
    }
    if (!language || [...language].length > 80 || language.includes('\0')) return reject('language', 'invalidLanguage')
    if (!style || [...style].length > 2000 || style.includes('\0')) return reject('style', 'invalidStyle')
    if (!Number.isInteger(limit) || limit < 1 || limit > 4096) return reject('limit', 'invalidLimit')

    setSaving(true)
    setError(null)
    try {
      await savePublicationSettings(channel.id, {
        language, style, max_characters: limit,
        auto_publish: automatic === state.settings.auto_publish ? undefined : automatic,
      })
      onSaved()
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 401) onExpired()
      else if (failure instanceof ApiError && failure.status === 422) setError('rejectedSettings')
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
    <EditorDialog title={`${t.publication} · ${channel.name}`} busy={saving} onClose={onClose}>
      {state.phase === 'ready' ? (
        <form onSubmit={submit} noValidate aria-busy={saving} onInput={() => setError(null)}>
          <fieldset disabled={saving}>
            <label htmlFor="post-language">{t.postLanguage}</label>
            <input id="post-language" name="language" defaultValue={state.settings.language} required
              aria-invalid={error === 'invalidLanguage'}
              aria-describedby={error === 'invalidLanguage' ? 'issue' : undefined} />
            <label htmlFor="post-style">{t.postStyle}</label>
            <textarea id="post-style" name="style" rows={3} defaultValue={state.settings.style} required
              aria-invalid={error === 'invalidStyle'}
              aria-describedby={error === 'invalidStyle' ? 'issue' : undefined} />
            <label htmlFor="post-limit">{t.postLimit}</label>
            <input id="post-limit" name="limit" type="number" defaultValue={state.settings.max_characters}
              required min="1" max="4096" step="1" aria-invalid={error === 'invalidLimit'}
              aria-describedby={error === 'invalidLimit' ? 'issue' : undefined} />
            <label className="check-field">
              <input name="automatic" type="checkbox" defaultChecked={state.settings.auto_publish}
                aria-describedby="publish-help" /> {t.autoPublish}
            </label>
            <p id="publish-help" className="field-help">{t.publishHelp}</p>
            {error && <p id="issue" role="alert" className="error">{t[error]}</p>}
            <div className="editor-actions">
              <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
              <button type="submit" className="primary">{saving ? t.saving : t.save}</button>
            </div>
          </fieldset>
        </form>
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
