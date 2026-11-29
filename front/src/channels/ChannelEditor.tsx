import { useLayoutEffect, useRef, useState, type FormEvent } from 'react'
import { ApiError, saveChannel, type Channel } from '../api'
import type { Messages } from '../copy'

interface Props {
  channel?: Channel
  t: Messages
  onClose: () => void
  onSaved: (channel: Channel) => void
  onExpired: () => void
  onReload: () => void
}

function trimChannelField(value: string) {
  return value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '')
}

export function ChannelEditor({ channel, t, onClose, onSaved, onExpired, onReload }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const nameField = useRef<HTMLInputElement>(null)
  const topicField = useRef<HTMLTextAreaElement>(null)
  const [name, setName] = useState(channel?.name ?? '')
  const [topic, setTopic] = useState(channel?.topic ?? '')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<'invalidName' | 'invalidTopic' | 'invalidChannel' | 'saveFailed' | null>(null)

  useLayoutEffect(() => {
    const element = dialog.current!
    const opener = document.activeElement
    element.showModal()
    return () => {
      element.close()
      if (opener instanceof HTMLElement) opener.focus()
    }
  }, [])

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (saving) return
    if (error === 'saveFailed') {
      onReload()
      return
    }
    const settings = { name: trimChannelField(name), topic: trimChannelField(topic) }
    if (!settings.name || [...settings.name].length > 120) {
      setError('invalidName')
      nameField.current?.focus()
      return
    }
    if (!settings.topic || [...settings.topic].length > 2000) {
      setError('invalidTopic')
      topicField.current?.focus()
      return
    }

    setError(null)
    setSaving(true)
    try {
      const saved = await saveChannel(settings, channel?.id)
      onSaved(saved)
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 401) {
        onExpired()
        return
      }
      setError(failure instanceof ApiError && failure.status === 422 ? 'invalidChannel' : 'saveFailed')
      setSaving(false)
    }
  }

  return (
    <dialog ref={dialog} className="channel-editor" aria-labelledby="editor-title"
      onCancel={event => { event.preventDefault(); if (!saving) onClose() }}>
      <form onSubmit={submit} aria-busy={saving} noValidate>
        <h2 id="editor-title">{channel ? t.editChannel : t.createChannel}</h2>
        <fieldset disabled={saving}>
          <label htmlFor="channel-name">{t.channelName}</label>
          <input id="channel-name" ref={nameField} value={name} required readOnly={error === 'saveFailed'}
            aria-describedby={error === 'invalidName' ? 'editor-error' : undefined}
            aria-invalid={error === 'invalidName'} onChange={e => { setName(e.target.value); setError(null) }} />
          <label htmlFor="channel-topic">{t.topic}</label>
          <textarea id="channel-topic" ref={topicField} value={topic} required rows={4}
            readOnly={error === 'saveFailed'}
            aria-describedby={error === 'invalidTopic' ? 'editor-error' : undefined}
            aria-invalid={error === 'invalidTopic'} onChange={e => { setTopic(e.target.value); setError(null) }} />
          {error && <p id="editor-error" role="alert" className="error">{t[error]}</p>}
          <div className="editor-actions">
            <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
            <button type="submit" className="primary">
              {error === 'saveFailed' ? t.checkList : saving ? t.saving : t.save}
            </button>
          </div>
        </fieldset>
      </form>
    </dialog>
  )
}
