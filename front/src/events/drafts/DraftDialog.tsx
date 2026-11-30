import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api'
import { EditorDialog } from '../../components/EditorDialog'
import { ReadResult } from '../../components/ReadResult'
import type { Messages } from '../../copy'
import { changeDraft, draftPath, latestDraft, type Draft, type DraftAction } from './api'
import { DraftHistory } from './DraftHistory'
import { DraftText } from './DraftText'

interface Props {
  channel: number
  id: string
  t: Messages
  readOnly?: boolean
  onClose: () => void
  onExpired: () => void
}

interface Edit {
  version: string
  body: string
  footer: string
}

export function DraftDialog({ channel, id, t, readOnly, onClose, onExpired }: Props) {
  const path = draftPath(channel, id)
  const load = useCallback((signal: AbortSignal) => latestDraft(path, signal), [path])
  const [revision, setRevision] = useState(0)
  const [busy, setBusy] = useState(false)
  const [edit, setEdit] = useState<Edit>()
  return (
    <EditorDialog title={`${t.draft} · ${t.event} #${id}`} busy={busy} onClose={onClose}>
      <ReadResult key={revision} load={load} onExpired={onExpired} labels={{
        loading: t.loadingDraft, missing: t.eventMissing, failed: t.draftReadFailed, retry: t.retry,
      }}>{initial => <DraftWorkspace readOnly={readOnly} path={path} initial={initial} t={t} onExpired={onExpired}
        edit={edit} setEdit={setEdit} busy={busy} setBusy={setBusy}
        reload={() => setRevision(n => n + 1)} />}</ReadResult>
      <div className="editor-actions">
        <button className="secondary" disabled={busy} onClick={onClose}>{t.close}</button>
      </div>
    </EditorDialog>
  )
}

interface WorkspaceProps {
  readOnly?: boolean
  path: string
  initial: Draft | null
  t: Messages
  onExpired: () => void
  busy: boolean
  setBusy: (value: boolean) => void
  reload: () => void
  edit?: Edit
  setEdit: (edit?: Edit) => void
}

type Issue = 'draftConflict' | 'draftInputsConflict' | 'draftUncertain' | 'eventMissing' |
  'invalidDraftEdit' | 'draftLimitOrModel' | 'draftGenerationFailed' | 'probeKey' | 'modelTimeout'

function DraftWorkspace(props: WorkspaceProps) {
  const { path, initial, t, onExpired, busy, setBusy, reload, edit, setEdit, readOnly } = props
  const [saved, setSaved] = useState(initial)
  const [history, setHistory] = useState<string>()
  const [issue, setIssue] = useState<Issue>()
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function apply(action: DraftAction) {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setIssue(undefined)
    setBusy(true)
    try {
      const result = await changeDraft(path, saved?.version ?? '0', action, controller.signal)
      if (controller.signal.aborted) return
      setSaved(result)
      setEdit(undefined)
    } catch (failure) {
      if (controller.signal.aborted) return
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) return onExpired()
      if (status === 404) setIssue('eventMissing')
      else if (status === 409) setIssue(action.kind === 'generate' ? 'draftInputsConflict' : 'draftConflict')
      else if (status === 422) setIssue(action.kind === 'edit' ? 'invalidDraftEdit' : 'draftLimitOrModel')
      else if (status === 502 && action.kind === 'generate') setIssue('draftGenerationFailed')
      else if (status === 504 && action.kind === 'generate') setIssue('modelTimeout')
      else if (status === 503 && action.kind === 'generate') setIssue('probeKey')
      else setIssue('draftUncertain')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  function startEdit(draft: Draft) {
    const start = draft.text.lastIndexOf('\n\n')
    setIssue(undefined)
    setEdit({ version: draft.version, body: draft.text.slice(0, start), footer: draft.text.slice(start) })
  }

  if (history && saved) return <DraftHistory path={path} version={history} latest={saved.version}
    select={setHistory} t={t} onExpired={onExpired} reload={reload} />

  const previous = saved && BigInt(saved.version) > 1n && <button className="secondary"
    onClick={() => setHistory(String(BigInt(saved.version) - 1n))}>{t.previousDraft}</button>
  if (readOnly) return saved ? <><DraftText draft={saved} t={t} />{previous}</> : <p>{t.noDraft}</p>

  const mustRead = issue === 'draftUncertain' || issue === 'draftConflict' || issue === 'draftInputsConflict' ||
    issue === 'eventMissing'
  const text = edit ? edit.body + edit.footer : ''
  const length = [...text].length
  const stale = edit && edit.version !== saved?.version
  return (
    <>
      {saved ? <DraftText draft={saved} t={t} /> : <p>{t.noDraft}</p>}
      {issue && <p role="alert" className="error">{t[issue]}</p>}
      {busy && <p role="status">{t.saving}</p>}
      <fieldset disabled={busy} aria-busy={busy} className="draft-controls">
        {edit ? <>
          <label>{t.editBody} · v{edit.version}
            <textarea dir="auto" rows={6} value={edit.body} readOnly={!!stale || mustRead}
              onChange={e => setEdit({ ...edit, body: e.target.value })} />
          </label>
          {stale ? <p role="status">{t.draftEditStale}</p> : <>
            <p className="draft-text">{edit.footer.trimStart()}</p>
            <p className="field-help">{t.draftLength} · {length} / {saved?.max_characters}</p>
            {!mustRead && saved && <button className="secondary"
              disabled={!edit.body.trim() || length > saved.max_characters}
              onClick={() => apply({ kind: 'edit', text })}>{t.save}</button>}
          </>}
          <button className="secondary" onClick={() => { setEdit(undefined); if (!mustRead) setIssue(undefined) }}>
            {t.cancel}
          </button>
        </> : !mustRead && <>
          <button className="secondary" onClick={() => apply({ kind: 'generate' })}>
            {saved ? t.regenerateDraft : t.generateDraft}
          </button>
          {saved && <>
            <button className="secondary" onClick={() => startEdit(saved)}>{t.editDraft}</button>
            {previous}
            {(['approved', 'rejected', 'pending'] as const).filter(status => status !== saved.review_status)
              .map(status => <button className="secondary" key={status}
                onClick={() => apply({ kind: 'review', status })}>{t.reviewActions[status]}</button>)}
          </>}
        </>}
        {mustRead && <button className="secondary" onClick={reload}>{t.readDraft}</button>}
      </fieldset>
    </>
  )
}
