import { useCallback, useState } from 'react'
import type { Messages } from '../copy'
import { EditorDialog } from '../components/EditorDialog'
import { MaterialArticle } from './MaterialArticle'
import { EventAssignment, type AssignmentConflict } from './EventAssignment'
import { Assessment } from './Assessment'
import { materialDetails } from './api'
import { MaterialRead } from './MaterialRead'

interface Props {
  channel: number
  id: string
  t: Messages
  onChanged: () => void
  onClose: () => void
  onExpired: () => void
}

export function MaterialDialog({ channel, id, t, onClose, onChanged, onExpired }: Props) {
  const [busy, setBusy] = useState(false)
  const [revision, setRevision] = useState(0)
  const [conflict, setConflict] = useState<AssignmentConflict>()

  function reload(conflicted?: AssignmentConflict) {
    setConflict(conflicted)
    setRevision(n => n + 1)
    onChanged()
  }

  const load = useCallback((signal: AbortSignal) => materialDetails(channel, id, signal), [channel, id])

  return (
    <EditorDialog title={t.materialDetails} busy={busy} onClose={onClose}>
      <MaterialRead key={revision} t={t} load={load} onExpired={onExpired}>{item => (
        <article className="material-details">
          <MaterialArticle item={item} t={t} />
          <fieldset disabled={busy} className="material-tools">
            <Assessment channel={channel} id={id} t={t} onExpired={onExpired} onBusy={setBusy} onChanged={reload} />
            <EventAssignment channel={channel} material={item} t={t} conflict={conflict} onReload={reload}
              onExpired={onExpired} onBusy={setBusy} />
          </fieldset>
        </article>
      )}</MaterialRead>
      <div className="editor-actions">
        <button className="secondary" disabled={busy} onClick={onClose}>{t.close}</button>
      </div>
    </EditorDialog>
  )
}
