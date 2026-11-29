import { useCallback, useState } from 'react'
import type { Messages } from '../copy'
import { EditorDialog } from '../components/EditorDialog'
import { Timestamp } from '../components/Timestamp'
import { EventAssignment } from './EventAssignment'
import { SourceLink } from './SourceLink'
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
  const [conflict, setConflict] = useState(false)

  function reload(conflicted = false) {
    setConflict(conflicted)
    setRevision(n => n + 1)
    onChanged()
  }

  const load = useCallback((signal: AbortSignal) => materialDetails(channel, id, signal), [channel, id])

  return (
    <EditorDialog title={t.materialDetails} busy={busy} onClose={onClose}>
      <MaterialRead key={revision} t={t} load={load} onExpired={onExpired}>{item => (
        <article className="material-details">
          {item.title && <h3>{item.title}</h3>}
          <dl>
            <dt>{t.sourceUrl}</dt><dd><SourceLink url={item.article_url} /></dd>
            <dt>{t.collectedAt}</dt><dd><Timestamp value={item.collected_at} /></dd>
            {item.published_at && <><dt>{t.publishedAt}</dt><dd><Timestamp value={item.published_at} /></dd></>}
            {item.feed_urls.length > 0 && <>
              <dt>{t.sourceFeeds}</dt><dd><ul>{item.feed_urls.map(url =>
                <li key={url}><SourceLink url={url} /></li>)}</ul></dd>
            </>}
          </dl>
          {item.body ? <details><summary>{t.sourceBody}</summary><pre>{item.body}</pre></details> :
            <p className="field-help">{t.noBody}</p>}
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
