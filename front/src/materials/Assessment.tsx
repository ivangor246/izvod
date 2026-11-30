import { useEffect, useRef, useState } from 'react'
import { ApiError } from '../api'
import { Timestamp } from '../components/Timestamp'
import type { Messages } from '../copy'
import { assessMaterial, savedAssessment, type SavedAssessment } from './api'

interface Props {
  channel: number
  id: string
  t: Messages
  onExpired: () => void
  onBusy: (busy: boolean) => void
  onChanged: () => void
}

type Phase = 'loading' | 'ready' | 'running' | 'readFailed' | 'uncertain' | 'missing'
type Issue = 'modelTimeout' | 'probeMissing' | 'probeInvalid' | 'probeKey' | 'assessmentFailed'

function AssessmentResult({ saved, t }: { saved: SavedAssessment; t: Messages }) {
  return (
    <>
      <dl className="assessment-ratings">
        {(['relevance', 'timeliness', 'interest'] as const).map(metric => (
          <div key={metric}><dt>{t[metric]}</dt><dd>{t.ratings[saved.result[metric]]}</dd></div>
        ))}
      </dl>
      <p className="assessment-reason">{saved.result.reason}</p>
      <dl>
        <dt>{t.assessmentTopic}</dt><dd>{saved.topic}</dd>
        <dt>{t.aiModel}</dt><dd>{saved.provider} · {saved.model}</dd>
        <dt>{t.assessedAt}</dt><dd><Timestamp value={saved.assessed_at} /></dd>
      </dl>
    </>
  )
}

export function Assessment({ channel, id, t, onExpired, onBusy, onChanged }: Props) {
  const [saved, setSaved] = useState<SavedAssessment | null>(null)
  const [phase, setPhase] = useState<Phase>('loading')
  const [issue, setIssue] = useState<Issue>()
  const [revision, setRevision] = useState(0)
  const pending = useRef<AbortController | null>(null)

  useEffect(() => {
    const controller = new AbortController()
    async function read() {
      try {
        const result = await savedAssessment(channel, id, controller.signal)
        if (controller.signal.aborted) return
        setSaved(result)
        setPhase('ready')
      } catch (failure) {
        if (controller.signal.aborted) return
        if (failure instanceof ApiError && failure.status === 401) onExpired()
        else setPhase('readFailed')
      }
    }
    void read()
    return () => controller.abort()
  }, [channel, id, onExpired, revision])

  useEffect(() => () => pending.current?.abort(), [])

  function reload() {
    setIssue(undefined)
    setPhase('loading')
    setRevision(value => value + 1)
  }

  async function assess() {
    if (phase !== 'ready' || pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setIssue(undefined)
    setPhase('running')
    onBusy(true)
    try {
      await assessMaterial(channel, id, controller.signal)
      if (!controller.signal.aborted) onChanged()
    } catch (failure) {
      if (controller.signal.aborted) return
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) return onExpired()
      if (code === 404) return setPhase('missing')
      const issues: Partial<Record<number, Issue>> = {
        409: 'probeMissing', 422: 'probeInvalid', 502: 'assessmentFailed', 503: 'probeKey', 504: 'modelTimeout',
      }
      const message = issues[code]
      if (message) {
        setIssue(message)
        setPhase('ready')
      } else setPhase('uncertain')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) onBusy(false)
    }
  }

  return (
    <section className="material-assessment" aria-labelledby="assessment-title">
      <h3 id="assessment-title">{t.assessment}</h3>
      {saved && <AssessmentResult saved={saved} t={t} />}
      {phase === 'ready' && !saved && <p>{t.noAssessment}</p>}
      {phase === 'loading' && <p role="status">{t.loadingAssessment}</p>}
      {phase === 'missing' && <p className="error" role="alert">{t.materialMissing}</p>}
      {(phase === 'uncertain' || phase === 'readFailed') && <>
        <p role="alert" className="error">{phase === 'uncertain' ? t.assessmentUnknown : t.assessmentLoadFailed}</p>
        <button className="secondary" onClick={phase === 'uncertain' ? () => onChanged() : reload}>
          {t.loadAssessment}
        </button>
      </>}
      {issue && <p role="alert" className="error">{t[issue]}</p>}
      {(phase === 'ready' || phase === 'running') && <>
        <p className="field-help">{t.assessmentHelp}</p>
        <button className="secondary" disabled={phase === 'running'} onClick={assess}>
          {phase === 'running' ? t.assessing : saved ? t.reassess : t.assess}
        </button>
      </>}
    </section>
  )
}
