import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../api'
import { ReadResult } from '../components/ReadResult'
import { EvidenceReport } from './EvidenceReport'
import type { Messages } from '../copy'
import { checkEvidence, savedEvidence, type SavedEvidence } from './evidence'

interface Props {
  channel: number
  id: string
  t: Messages
  onExpired: () => void
  onReload: () => void
}

export function EventEvidence(props: Props) {
  const { channel, id, t, onExpired } = props
  const load = useCallback((signal: AbortSignal) => savedEvidence(channel, id, signal), [channel, id])
  return (
    <section aria-labelledby="evidence-title" className="event-evidence">
      <h2 id="evidence-title">{t.evidence}</h2>
      <ReadResult load={load} onExpired={onExpired} labels={{
        loading: t.loadingEvidence, failed: t.evidenceReadFailed, missing: t.eventMissing, retry: t.retry,
      }}>{saved => <EvidenceCheck {...props} initial={saved} />}</ReadResult>
    </section>
  )
}

type Issue = 'modelTimeout' | 'eventMissing' | 'evidenceConflict' | 'probeInvalid' | 'evidenceFailed'
  | 'probeKey' | 'evidenceUncertain'

const errors: Partial<Record<number, Issue>> = {
  404: 'eventMissing', 409: 'evidenceConflict', 422: 'probeInvalid', 502: 'evidenceFailed', 503: 'probeKey',
  504: 'modelTimeout',
}

function EvidenceCheck({ channel, id, t, initial, onExpired, onReload }: Props & { initial: SavedEvidence | null }) {
  const [saved, setSaved] = useState(initial)
  const [busy, setBusy] = useState(false)
  const [issue, setIssue] = useState<Issue>()
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function check() {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setBusy(true)
    setIssue(undefined)
    try {
      const result = await checkEvidence(channel, id, controller.signal)
      if (!controller.signal.aborted) setSaved(result)
    } catch (failure) {
      if (controller.signal.aborted) return
      if (failure instanceof ApiError && failure.status === 401) return onExpired()
      setIssue(errors[failure instanceof ApiError ? failure.status : 0] ?? 'evidenceUncertain')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  const reload = issue === 'eventMissing' || issue === 'evidenceUncertain' || issue === 'evidenceConflict'
  return (
    <>
      {saved ? <EvidenceReport saved={saved} t={t} /> : <p>{t.noEvidence}</p>}
      {issue && <p className="error" role="alert">{t[issue]}</p>}
      {reload ? <button className="secondary" onClick={onReload}>{t.readEvidence}</button> : <>
        <p className="field-help">{t.evidenceHelp}</p>
        <button className="secondary" disabled={busy} onClick={check}>
          {busy ? t.checkingEvidence : saved ? t.recheckEvidence : t.checkEvidence}
        </button>
      </>}
    </>
  )
}
