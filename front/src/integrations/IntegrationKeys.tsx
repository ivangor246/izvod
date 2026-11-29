import { useEffect, useRef, useState, type FormEvent } from 'react'
import { ApiError, credentialStatus, integrations, removeCredential, saveCredential, type Integration } from '../api'
import { EditorDialog } from '../components/EditorDialog'
import type { Messages } from '../copy'

interface Props {
  t: Messages
  onExpired: () => void
}

export function IntegrationKeys({ t, onExpired }: Props) {
  const [open, setOpen] = useState(false)
  const [integration, setIntegration] = useState<Integration>('telegram')
  const [saving, setSaving] = useState(false)

  return (
    <>
      <button className="secondary" onClick={() => setOpen(true)}>{t.integrationKeys}</button>
      {open && <EditorDialog title={t.integrationKeys} busy={saving} onClose={() => setOpen(false)}>
        <p className="field-help">{t.sharedKey}</p>
        <label className="integration-picker">{t.integration}
          <select value={integration} disabled={saving} onChange={e => setIntegration(e.target.value as Integration)}>
            {Object.entries(integrations).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
          </select>
        </label>
        <CredentialForm key={integration} integration={integration} t={t} onExpired={onExpired}
          saving={saving} setSaving={setSaving} />
        <div className="editor-actions">
          <button className="secondary" disabled={saving} onClick={() => setOpen(false)}>{t.close}</button>
        </div>
      </EditorDialog>}
    </>
  )
}

type Status =
  | { view: 'loading' | 'failed' | 'unavailable' | 'uncertain' }
  | { view: 'ready'; configured: boolean; notice?: 'storedNotice' | 'removedNotice' }

interface FormProps extends Props {
  integration: Integration
  saving: boolean
  setSaving: (saving: boolean) => void
}

function CredentialForm({ integration, t, onExpired, saving, setSaving }: FormProps) {
  const [status, setStatus] = useState<Status>({ view: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [error, setError] = useState<'invalidKey' | 'keyTooLong'>()
  const [confirmRemoval, setConfirmRemoval] = useState(false)
  const [replacementUncertain, setReplacementUncertain] = useState(false)
  const field = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const { configured } = await credentialStatus(integration, controller.signal)
        if (!controller.signal.aborted) setStatus({ view: 'ready', configured })
      } catch (failure) {
        if (controller.signal.aborted) return
        const code = failure instanceof ApiError ? failure.status : 0
        if (code === 401) onExpired()
        else setStatus({ view: code === 503 ? 'unavailable' : 'failed' })
      }
    }
    void load()
    return () => controller.abort()
  }, [integration, attempt, onExpired])

  async function change(key: string | null) {
    if (status.view !== 'ready' || saving) return
    setSaving(true)
    setConfirmRemoval(false)
    setError(undefined)
    try {
      if (key === null) await removeCredential(integration)
      else await saveCredential(integration, key)
      setStatus({ view: 'ready', configured: key !== null, notice: key === null ? 'removedNotice' : 'storedNotice' })
      setReplacementUncertain(false)
    } catch (failure) {
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) onExpired()
      else if (code === 503) setStatus({ view: 'unavailable' })
      else if (code === 422 || code === 413) setError(code === 413 ? 'keyTooLong' : 'invalidKey')
      else {
        setReplacementUncertain(key !== null && status.configured)
        setStatus({ view: 'uncertain' })
      }
    } finally {
      setSaving(false)
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    const input = field.current
    if (!input || saving) return
    const key = input.value
    if (!key || /[^!-~]/.test(key)) {
      setError('invalidKey')
      input.focus()
      return
    }
    input.value = ''
    void change(key)
  }

  if (status.view !== 'ready') {
    if (status.view === 'loading') return <p role="status">{t.loadingSettings}</p>
    const messages = { failed: t.loadSettingsFailed, unavailable: t.masterKeyMissing, uncertain: t.keyUncertain }
    return (
      <>
        <p role="alert" className="error">{messages[status.view]}</p>
        <button className="secondary" onClick={() => { setStatus({ view: 'loading' }); setAttempt(n => n + 1) }}>
          {status.view === 'uncertain' ? t.checkKey : t.retry}
        </button>
      </>
    )
  }

  const description = status.notice ?? (status.configured ? 'keyStored' : 'keyAbsent')
  return (
    <>
      <p role="status">{t[description]}</p>
      {replacementUncertain && status.configured && <p className="field-help">{t.replacementUncertain}</p>}
      {confirmRemoval ? (
        <>
          <p>{t.confirmRemoval}</p>
          <div className="editor-actions">
            <button className="secondary" onClick={() => setConfirmRemoval(false)}>{t.cancel}</button>
            <button className="primary" onClick={() => { void change(null) }}>{t.removeKey}</button>
          </div>
        </>
      ) : (
        <form onSubmit={submit} noValidate aria-busy={saving}>
          <fieldset disabled={saving}>
            <label htmlFor="integration-key">{integration === 'telegram' ? t.tokenLabel : t.keyLabel}</label>
            <input id="integration-key" ref={field} type="password" required autoComplete="new-password"
              autoCapitalize="none" spellCheck={false} aria-invalid={Boolean(error)}
              aria-describedby={error ? 'key-error' : undefined} onChange={() => setError(undefined)} />
            {error && <p id="key-error" role="alert" className="error">{t[error]}</p>}
            <div className="editor-actions">
              {status.configured && <button type="button" className="channel-link"
                onClick={() => { setError(undefined); setConfirmRemoval(true) }}>{t.removeKey}</button>}
              <button type="submit" className="primary">
                {saving ? t.saving : status.configured ? t.replaceKey : t.save}
              </button>
            </div>
          </fieldset>
        </form>
      )}
    </>
  )
}
