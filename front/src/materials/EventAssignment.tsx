import { useEffect, useRef, useState } from 'react'
import { eventPath } from '../events/api'
import { ApiError } from '../api'
import type { Messages } from '../copy'
import { attachMaterial, classifyMaterial, createMaterialEvent, type Material } from './api'
import { EventCandidate, EventPicker } from './EventPicker'

export type AssignmentConflict = 'classification' | 'assignment'

interface Props {
  channel: number
  material: Material
  t: Messages
  conflict?: AssignmentConflict
  onReload: (conflict?: AssignmentConflict) => void
  onExpired: () => void
  onBusy: (busy: boolean) => void
}

type Issue = 'modelTimeout' | 'assignmentUnknown' | 'classifyFailed' | 'assignmentMissing'
  | 'materialMissing' | 'probeKey' | 'probeInvalid'

export function EventAssignment({ channel, material, t, conflict, onReload, onExpired, onBusy }: Props) {
  const [issue, setIssue] = useState<Issue>()
  const [busy, setBusy] = useState(false)
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function assign(operation: AssignmentConflict, write: (signal: AbortSignal) => Promise<Response>) {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setBusy(true)
    onBusy(true)
    setIssue(undefined)
    try {
      await write(controller.signal)
      if (!controller.signal.aborted) onReload()
    } catch (failure) {
      if (controller.signal.aborted) return
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) onExpired()
      else if (code === 409) onReload(operation)
      else if (code === 404) setIssue(operation === 'assignment' ? 'assignmentMissing' : 'materialMissing')
      else if (operation === 'assignment') setIssue('assignmentUnknown')
      else if (code === 504) setIssue('modelTimeout')
      else if (code === 502) setIssue('classifyFailed')
      else if (code === 503) setIssue('probeKey')
      else if (code === 422) setIssue('probeInvalid')
      else setIssue('assignmentUnknown')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) {
        setBusy(false)
        onBusy(false)
      }
    }
  }

  function attach(event: string) {
    void assign('assignment', signal => attachMaterial(channel, material.id, event, signal))
  }

  const review = material.classification_review_required
  const candidates = material.matching_event_ids
  const check = issue === 'assignmentUnknown' || issue === 'materialMissing' || issue === 'assignmentMissing'
  return (
    <section className="material-assignment" aria-labelledby="assignment-title">
      <h3 id="assignment-title">{t.event}</h3>
      {conflict === 'assignment' && <p className="error" role="alert">{t.assignmentConflict}</p>}
      {material.event_id ? <p><a className="channel-link" href={eventPath(channel, material.event_id)}>
        {t.event} #{material.event_id}
      </a></p> : <>
        {conflict === 'classification' && !review && <p className="error" role="alert">{t.classifyConflict}</p>}
        {issue && <p className="error" role="alert">{t[issue]}</p>}
        {check ? <button className="secondary" onClick={() => onReload()}>{t.readAssignment}</button> : (
          <fieldset disabled={busy} aria-busy={busy}>
            {review && <>
              <p>{candidates.length ? t.chooseMatch : t.legacyReview}</p>
              {candidates.map(event => <EventCandidate key={event} channel={channel} event={event} t={t}
                onExpired={onExpired} onAttach={() => attach(event)} />)}
            </>}
            <EventPicker channel={channel} t={t} onExpired={onExpired} onChoose={attach} />
            <button className="secondary" onClick={() => {
              void assign('assignment', signal => createMaterialEvent(channel, material.id, signal))
            }}>{t.createEvent}</button>
            <p className="field-help">{t.classifyHelp}</p>
            <button className="secondary" onClick={() => {
              void assign('classification', signal => classifyMaterial(channel, material.id, signal))
            }}>{t.classify}</button>
          </fieldset>
        )}
      </>}
    </section>
  )
}
