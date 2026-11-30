import { useCallback } from 'react'
import { ReadResult } from '../../components/ReadResult'
import type { Messages } from '../../copy'
import { draftRevision } from './api'
import { DraftText } from './DraftText'

interface HistoryProps {
  path: string
  version: string
  latest: string
  select: (version: string) => void
  t: Messages
  onExpired: () => void
  reload: () => void
}

export function DraftHistory({ path, version, latest, select, t, onExpired, reload }: HistoryProps) {
  const load = useCallback((signal: AbortSignal) => draftRevision(path, version, signal), [path, version])
  const current = BigInt(version)
  return (
    <>
      <ReadResult key={version} load={load} onExpired={onExpired} labels={{
        loading: t.loadingDraft, failed: t.draftReadFailed, missing: t.missingRevision, retry: t.retry,
      }}>{draft => <DraftText draft={draft} t={t} />}</ReadResult>
      <div className="draft-controls">
        {current > 1n && <button className="secondary"
          onClick={() => select(String(current - 1n))}>{t.previousDraft}</button>}
        {current + 1n < BigInt(latest) && <button className="secondary"
          onClick={() => select(String(current + 1n))}>{t.nextDraft}</button>}
        <button className="secondary" onClick={reload}>{t.readDraft}</button>
      </div>
    </>
  )
}
