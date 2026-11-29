import { useState, type FormEvent } from 'react'
import { publicationSettings, savePublicationSettings, type PublicationSettings } from '../api'
import { SettingsDialog, type SettingsEditorProps, type SaveSettings } from './SettingsDialog'
import { trimChannelField } from './fields'

type FieldError = 'invalidLanguage' | 'invalidStyle' | 'invalidLimit'

export function PublicationEditor(props: SettingsEditorProps) {
  const { channel, t, onClose } = props
  const [error, setError] = useState<FieldError | null>(null)

  function submit(event: FormEvent<HTMLFormElement>, settings: PublicationSettings, save: SaveSettings) {
    event.preventDefault()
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

    setError(null)
    void save(() => savePublicationSettings(channel.id, {
      language, style, max_characters: limit,
      auto_publish: automatic === settings.auto_publish ? undefined : automatic,
    }))
  }

  return (
    <SettingsDialog {...props} title={t.publication} load={publicationSettings} rejection={t.rejectedSettings}>
      {(settings, save, saving) => (
        <form onSubmit={event => submit(event, settings, save)} noValidate aria-busy={saving}
          onInput={() => setError(null)}>
          <fieldset disabled={saving}>
            <label htmlFor="post-language">{t.postLanguage}</label>
            <input id="post-language" name="language" defaultValue={settings.language} required
              aria-invalid={error === 'invalidLanguage'}
              aria-describedby={error === 'invalidLanguage' ? 'issue' : undefined} />
            <label htmlFor="post-style">{t.postStyle}</label>
            <textarea id="post-style" name="style" rows={3} defaultValue={settings.style} required
              aria-invalid={error === 'invalidStyle'}
              aria-describedby={error === 'invalidStyle' ? 'issue' : undefined} />
            <label htmlFor="post-limit">{t.postLimit}</label>
            <input id="post-limit" name="limit" type="number" defaultValue={settings.max_characters}
              required min="1" max="4096" step="1" aria-invalid={error === 'invalidLimit'}
              aria-describedby={error === 'invalidLimit' ? 'issue' : undefined} />
            <label className="check-field">
              <input name="automatic" type="checkbox" defaultChecked={settings.auto_publish}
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
      )}
    </SettingsDialog>
  )
}
