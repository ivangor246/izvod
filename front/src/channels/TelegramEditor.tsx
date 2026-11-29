import { useRef, useState, type FormEvent } from 'react'
import {
  linkTelegramDestination, telegramDestination, unlinkTelegramDestination, type TelegramDestination,
} from '../api'
import type { Messages } from '../copy'
import { SettingsDialog, type SettingsEditorProps } from './SettingsDialog'

interface FormProps {
  destination: TelegramDestination | null
  t: Messages
  saving: boolean
  onLink: (reference: number | string) => void
  onUnlink: () => void
  onClose: () => void
}

function DestinationForm({ destination, t, saving, onLink, onUnlink, onClose }: FormProps) {
  const currentId = destination?.chat_id.toString() ?? ''
  const [reference, setReference] = useState(currentId)
  const [invalid, setInvalid] = useState(false)
  const field = useRef<HTMLInputElement>(null)

  function submit(event: FormEvent) {
    event.preventDefault()
    const value = reference.trim()
    if (/^@[A-Za-z0-9_]+$/.test(value)) return onLink(value)
    const id = Number(value)
    if (/^-\d+$/.test(value) && Number.isSafeInteger(id) && id < 0) return onLink(id)
    setInvalid(true)
    field.current?.focus()
  }

  return (
    <form onSubmit={submit} aria-busy={saving} noValidate>
      {destination ? (
        <div className="destination-summary">
          <h3>{t.linkedChannel}</h3>
          <p><strong>{destination.title}</strong> <code>{destination.chat_id}</code></p>
          <p className="field-help">{t.botId} <code>{destination.bot_id}</code> · {t.verifiedAt}{' '}
            <time dateTime={destination.verified_at}>
              {new Date(destination.verified_at).toLocaleString(document.documentElement.lang)}
            </time>
          </p>
        </div>
      ) : <p className="field-help">{t.noDestination}</p>}
      <fieldset disabled={saving}>
        <label htmlFor="telegram-chat">{t.chatReference}</label>
        <input ref={field} id="telegram-chat" value={reference} required autoCapitalize="none" spellCheck={false}
          aria-invalid={invalid} aria-describedby={invalid ? 'chat-help chat-error' : 'chat-help'}
          onChange={event => { setReference(event.target.value); setInvalid(false) }} />
        <p className="field-help" id="chat-help">{t.chatHelp}</p>
        {invalid && <p id="chat-error" role="alert" className="error">{t.invalidChat}</p>}
        <div className="editor-actions">
          {destination && <button type="button" className="channel-link" onClick={onUnlink}>{t.unlinkChat}</button>}
          <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
          <button type="submit" className="primary">
            {saving ? t.saving : destination && reference.trim() === currentId ? t.verifyChat : t.linkChat}
          </button>
        </div>
      </fieldset>
    </form>
  )
}

export function TelegramEditor(props: SettingsEditorProps) {
  const { t, channel, onClose } = props

  function rejection(status: number) {
    if (status === 503) return t.telegramCredential
    if (status === 502) return t.telegramUnavailable
    if (status === 422 || status === 413) return t.telegramRejected
  }

  return (
    <SettingsDialog {...props} title={t.telegram} load={telegramDestination} rejection={rejection}>
      {({ destination }, save, saving) => (
        <DestinationForm destination={destination} t={t} saving={saving} onClose={onClose}
          onLink={chat => { void save(() => linkTelegramDestination(channel.id, chat)) }}
          onUnlink={() => { void save(() => unlinkTelegramDestination(channel.id)) }} />
      )}
    </SettingsDialog>
  )
}
