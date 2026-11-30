import { useEffect, useRef, useState } from 'react'
import { ApiError } from '../api'
import { EditorDialog } from '../components/EditorDialog'
import type { Messages } from '../copy'
import { eventDetails, mergeEvent, type EventSummary } from './api'
import { EventList } from './EventList'

interface Props {
  channel: number
  source: string
  t: Messages
  onClose: () => void
  onMerged: (target: string) => void
  onExpired: () => void
}

type Issue = 'mergeMissing' | 'mergeConflict' | 'mergeUnknown' | 'mergeUnchanged'

export function MergeDialog({ channel, source, t, onClose, onMerged, onExpired }: Props) {
  const [target, setTarget] = useState<EventSummary>()
  const [cursors, setCursors] = useState<string[]>([])
  const [issue, setIssue] = useState<Issue>()
  const [retryOnly, setRetryOnly] = useState(false)
  const [busy, setBusy] = useState(false)
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function submit(check: boolean) {
    if (!target || pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setBusy(true)
    try {
      if (check) {
        const saved = await eventDetails(channel, source, controller.signal)
        if (controller.signal.aborted) return
        if (saved.merged_into) onMerged(saved.merged_into)
        else setIssue('mergeUnchanged')
      } else {
        const saved = await mergeEvent(channel, source, target.id, controller.signal)
        if (!controller.signal.aborted) onMerged(saved.event_id)
      }
    } catch (failure) {
      if (controller.signal.aborted) return
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) onExpired()
      else if (status === 404) { setIssue('mergeMissing'); setRetryOnly(false) }
      else if (status === 409) { setIssue('mergeConflict'); setRetryOnly(false) }
      else { setIssue('mergeUnknown'); setRetryOnly(true) }
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  const needsRead = issue === 'mergeUnknown' || issue === 'mergeConflict' || issue === 'mergeMissing'
  return (
    <EditorDialog title={t.mergeEvent + ' · #' + source} busy={busy} onClose={onClose}>
      {target ? <>
        <p>{t.mergeFrom} #{source}</p>
        <p>{t.mergeInto} <strong>{target.title} #{target.id}</strong></p>
        <p>{t.mergeEffect}</p>
        {issue && <p role={issue === 'mergeUnchanged' ? 'status' : 'alert'}>{t[issue]}</p>}
        <div className="channel-actions">
          {needsRead ? <button className="secondary" disabled={busy} onClick={() => submit(true)}>
            {t.checkMerge}
          </button> : <>
            <button className="primary" disabled={busy} onClick={() => submit(false)}>{t.confirmMerge}</button>
            {!retryOnly && <button className="secondary" disabled={busy}
              onClick={() => { setTarget(undefined); setIssue(undefined) }}>{t.changeMergeTarget}</button>}
          </>}
        </div>
      </> : <>
        <p>{t.chooseMergeTarget}</p>
        <EventList channel={channel} queue="" cursors={cursors} onPage={setCursors} t={t} onExpired={onExpired}>
          {item => item.id === source ? <span>{item.title} #{source} · {t.mergeFrom}</span> :
            <button className="channel-link" onClick={() => setTarget(item)}>{item.title} #{item.id}</button>}
        </EventList>
      </>}
      <div className="editor-actions">
        <button className="secondary" disabled={busy} onClick={onClose}>{t.close}</button>
      </div>
    </EditorDialog>
  )
}
