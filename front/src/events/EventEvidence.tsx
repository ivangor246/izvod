import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../api'
import { ReadResult } from '../components/ReadResult'
import { Timestamp } from '../components/Timestamp'
import type { Messages } from '../copy'
import { SourceLink } from '../materials/SourceLink'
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

type Issue = 'eventMissing' | 'evidenceConflict' | 'probeInvalid' | 'evidenceFailed' | 'probeKey' | 'evidenceUncertain'

const errors: Partial<Record<number, Issue>> = {
  404: 'eventMissing', 409: 'evidenceConflict', 422: 'probeInvalid', 502: 'evidenceFailed', 503: 'probeKey',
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
      {saved ? <Report saved={saved} t={t} /> : <p>{t.noEvidence}</p>}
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

function Report({ saved, t }: { saved: SavedEvidence; t: Messages }) {
  const { report } = saved
  return (
    <article className="material-details">
      <h3>{report.claim}</h3>
      <p>{report.reason}</p>
      <dl>
        <dt>{t.evidenceScore}</dt><dd>{report.score === null ? t.noScore : `${report.score}/100`}</dd>
        <dt>{t.coverage}</dt><dd>{report.sources.length} / {saved.total_materials}</dd>
        <dt>{t.evidencePolicy}</dt><dd>{saved.policy_accepted ? t.policyMet : t.policyUnmet}</dd>
        <dt>{t.aiModel}</dt><dd>{report.provider} · {report.model}</dd>
        <dt>{t.checkedAt}</dt><dd><Timestamp value={report.checked_at} /></dd>
      </dl>
      <h3>{t.checkedSources}</h3>
      <ul className="material-list">{report.sources.map(source => (
        <li key={source.material_id}>
          <p>{t.material} #{source.material_id} · {t.sourceRoles[source.role]}</p>
          <SourceLink url={source.article_url} />
          {source.origin_id !== null && <p>{t.reportingOrigin} #{source.origin_id}</p>}
          {source.origin_id === null && (source.role === 'primary' || source.role === 'supporting') &&
            <p>{t.originUnknown}</p>}
          {saved.authoritative_material_ids.includes(source.material_id) && <p>{t.authoritativeFeed}</p>}
        </li>
      ))}</ul>
    </article>
  )
}
