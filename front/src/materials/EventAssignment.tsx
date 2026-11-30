import { useCallback, useEffect, useRef, useState } from 'react'
import { eventPath } from '../events/api'
import { ApiError } from '../api'
import type { Messages } from '../copy'
import { attachMaterial, classifyMaterial, createMaterialEvent, eventRepresentative, type Material } from './api'
import { MaterialRead } from './MaterialRead'
import { SourceLink } from './SourceLink'

interface Props {
  channel: number
  material: Material
  t: Messages
  conflict: boolean
  onReload: (conflict?: boolean) => void
  onExpired: () => void
  onBusy: (busy: boolean) => void
}

interface CandidateProps {
  channel: number
  event: string
  t: Messages
  onExpired: () => void
  onAttach: () => void
}

function Candidate({ channel, event, t, onExpired, onAttach }: CandidateProps) {
  const [open, setOpen] = useState(false)
  const load = useCallback((signal: AbortSignal) => eventRepresentative(channel, event, signal), [channel, event])
  return (
    <details onToggle={e => setOpen(e.currentTarget.open)}>
      <summary>{t.event} #{event}</summary>
      {open && <MaterialRead t={t} load={load} onExpired={onExpired}>{item => (
        <>
          <p className="field-help">{t.representative}</p>
          {item.title && <strong>{item.title}</strong>}
          <p><SourceLink url={item.article_url} /></p>
          <button className="secondary" onClick={onAttach}>{t.attachEvent}</button>
        </>
      )}</MaterialRead>}
    </details>
  )
}

type Issue = 'assignmentUnknown' | 'classifyFailed' | 'materialMissing' | 'probeKey' | 'probeInvalid'

export function EventAssignment({ channel, material, t, conflict, onReload, onExpired, onBusy }: Props) {
  const [issue, setIssue] = useState<Issue>()
  const [busy, setBusy] = useState(false)
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function assign(write: (signal: AbortSignal) => Promise<Response>) {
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
      else if (code === 409) onReload(true)
      else if (code === 404) setIssue('materialMissing')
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

  const review = material.classification_review_required
  const candidates = material.matching_event_ids
  const check = issue === 'assignmentUnknown' || issue === 'materialMissing'
  return (
    <section className="material-assignment" aria-labelledby="assignment-title">
      <h3 id="assignment-title">{t.event}</h3>
      {material.event_id ? <p><a className="channel-link" href={eventPath(channel, material.event_id)}>
        {t.event} #{material.event_id}
      </a></p> : <>
        {conflict && !review && <p className="error" role="alert">{t.classifyConflict}</p>}
        {issue && <p className="error" role="alert">{t[issue]}</p>}
        {check ? <button className="secondary" onClick={() => onReload()}>{t.readAssignment}</button> : (
          <fieldset disabled={busy} aria-busy={busy}>
            {review && <>
              <p>{candidates.length ? t.chooseMatch : t.legacyReview}</p>
              {candidates.map(event => <Candidate key={event} channel={channel} event={event} t={t}
                onExpired={onExpired}
                onAttach={() => { void assign(signal => attachMaterial(channel, material.id, event, signal)) }} />)}
              <button className="secondary" onClick={() => {
                void assign(signal => createMaterialEvent(channel, material.id, signal))
              }}>{t.createEvent}</button>
            </>}
            <p className="field-help">{t.classifyHelp}</p>
            <button className="secondary" onClick={() => {
              void assign(signal => classifyMaterial(channel, material.id, signal))
            }}>{t.classify}</button>
          </fieldset>
        )}
      </>}
    </section>
  )
}
