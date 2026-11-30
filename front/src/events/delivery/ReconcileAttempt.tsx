import { useCallback, useState } from 'react'
import { ReadResult } from '../../components/ReadResult'
import type { Messages } from '../../copy'
import { draftRevision } from '../drafts/api'
import { validPositiveId } from '../../editorialApi'
import type { Delivery, DeliveryAction } from './api'

interface Props {
  delivery: Delivery
  draftPath: string
  t: Messages
  onExpired: () => void
  submit: (action: DeliveryAction) => void
}

export function ReconcileAttempt({ delivery, draftPath, t, onExpired, submit }: Props) {
  const [open, setOpen] = useState(false)
  const [outcome, setOutcome] = useState('')
  const [message, setMessage] = useState('')
  const load = useCallback((signal: AbortSignal) => draftRevision(draftPath, delivery.version, signal),
    [draftPath, delivery.version])
  return (
    <>
      <p>{t.inspectDelivery}</p>
      <details onToggle={e => setOpen(e.currentTarget.open)}>
        <summary>{t.attemptedText} · v{delivery.version}</summary>
        {open && <ReadResult load={load} onExpired={onExpired} labels={{
          loading: t.loadingDraft, failed: t.draftReadFailed, missing: t.missingRevision, retry: t.retry,
        }}>{draft => <p className="draft-text" dir="auto">{draft.text}</p>}</ReadResult>}
      </details>
      <form onSubmit={e => {
        e.preventDefault()
        if (outcome === 'sent' && validPositiveId(message)) {
          submit({ kind: 'sent', attempt: delivery.attempt_id, message })
        }
        if (outcome === 'not_sent') submit({ kind: 'not_sent', attempt: delivery.attempt_id })
      }}>
        <label className="integration-picker">{t.inspectionResult}
          <select value={outcome} onChange={e => setOutcome(e.target.value)} required>
            <option value="">{t.selectOutcome}</option>
            <option value="sent">{t.foundPost}</option>
            <option value="not_sent">{t.confirmedAbsent}</option>
          </select>
        </label>
        {outcome === 'sent' && <label>{t.messageId}
          <input value={message} inputMode="numeric" onChange={e => setMessage(e.target.value)} required />
        </label>}
        {outcome === 'not_sent' && <p className="field-help">{t.absenceHelp}</p>}
        <button type="submit" className="secondary"
          disabled={!outcome || (outcome === 'sent' && !validPositiveId(message))}>{t.saveOutcome}</button>
      </form>
    </>
  )
}
