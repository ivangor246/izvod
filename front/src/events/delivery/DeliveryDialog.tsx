import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api'
import { EditorDialog } from '../../components/EditorDialog'
import { ReadResult } from '../../components/ReadResult'
import type { Messages } from '../../copy'
import { draftPath } from '../drafts/api'
import { latestDelivery, updateDelivery, type Delivery, type DeliveryAction } from './api'
import { PublishDraft } from './PublishDraft'
import { ReconcileAttempt } from './ReconcileAttempt'

interface Props {
  channel: number
  event: string
  t: Messages
  onExpired: () => void
  onClose: () => void
}

type Issue = 'deliveryConflict' | 'resolutionConflict' | 'deliveryUncertain' | 'telegramCredential' |
  'telegramRejected' | 'deliveryMissing' | 'deliveryFailed'

export function DeliveryDialog({ channel, event, t, onExpired, onClose }: Props) {
  const path = `channels/${channel}/events/${event}/delivery`
  const load = useCallback((signal: AbortSignal) => latestDelivery(path, signal), [path])
  const [revision, setRevision] = useState(0)
  const [busy, setBusy] = useState(false)
  const [issue, setIssue] = useState<Issue>()
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  function reload() {
    setIssue(undefined)
    setRevision(n => n + 1)
  }

  async function write(action: DeliveryAction, saved: (delivery: Delivery) => void) {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setBusy(true)
    try {
      const result = await updateDelivery(path, action, controller.signal)
      if (!controller.signal.aborted) saved(result)
    } catch (failure) {
      if (controller.signal.aborted) return
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) onExpired()
      else if (status === 409) setIssue(action.kind === 'publish' ? 'deliveryConflict' : 'resolutionConflict')
      else if (status === 404) setIssue('deliveryMissing')
      else if (status === 503 && action.kind === 'publish') setIssue('telegramCredential')
      else if (status === 422 && action.kind === 'publish') setIssue('telegramRejected')
      else if (status === 502 && action.kind === 'publish') setIssue('deliveryFailed')
      else setIssue('deliveryUncertain')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  return (
    <EditorDialog title={`${t.telegramDelivery} · ${t.event} #${event}`} busy={busy} onClose={onClose}>
      {issue ? <p role="alert" className="error">{t[issue]}</p> :
        <ReadResult key={revision} load={load} onExpired={onExpired} labels={{
          loading: t.loadingDelivery, failed: t.deliveryReadFailed, missing: t.eventMissing, retry: t.retry,
        }}>{initial => <DeliveryActions initial={initial} channel={channel} event={event} t={t} onExpired={onExpired}
          busy={busy} write={write} />}</ReadResult>}
      <div className="editor-actions">
        <button className="secondary" disabled={busy} onClick={onClose}>{t.close}</button>
        <button className="secondary" disabled={busy} onClick={reload}>{t.readDelivery}</button>
      </div>
    </EditorDialog>
  )
}

interface ActionProps extends Omit<Props, 'onClose'> {
  initial: Delivery | null
  busy: boolean
  write: (action: DeliveryAction, saved: (receipt: Delivery) => void) => void
}

function DeliveryActions({ initial, channel, event, t, onExpired, busy, write }: ActionProps) {
  const [delivery, setDelivery] = useState(initial)
  const submit = (action: DeliveryAction) => write(action, setDelivery)
  return (
    <fieldset disabled={busy} aria-busy={busy} className="delivery-actions">
      {!delivery && <p>{t.noDelivery}</p>}
      {delivery && <section className="material-details" aria-label={t.deliveryRecord}>
        <h3>{t[delivery.state]} · v{delivery.version}</h3>
        <dl>
          <dt>{t.attemptId}</dt><dd>{delivery.attempt_id}</dd>
          <dt>{t.chatId}</dt><dd>{delivery.chat_id}</dd>
          <dt>{t.botId}</dt><dd>{delivery.bot_id}</dd>
          {delivery.state === 'sent' && <><dt>{t.messageId}</dt><dd>{delivery.message_id}</dd></>}
        </dl>
      </section>}
      {delivery?.state === 'unconfirmed' && <ReconcileAttempt delivery={delivery} draftPath={draftPath(channel, event)}
        t={t} onExpired={onExpired} submit={submit} />}
      {(!delivery || delivery.state === 'not_sent') && <PublishDraft channel={channel} event={event} t={t}
        onExpired={onExpired} publish={(version, destination) => submit({ kind: 'publish', version, destination })} />}
      {busy && <p role="status">{t.updatingDelivery}</p>}
    </fieldset>
  )
}
