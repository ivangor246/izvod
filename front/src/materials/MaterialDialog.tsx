import { useCallback } from 'react'
import type { Messages } from '../copy'
import { EditorDialog } from '../components/EditorDialog'
import { materialDetails } from './api'
import { MaterialRead } from './MaterialRead'

interface Props {
  channel: number
  id: string
  t: Messages
  onClose: () => void
  onExpired: () => void
}

function SourceLink({ url }: { url: string }) {
  if (!/^https?:\/\//i.test(url)) return <span>{url}</span>
  return <a className="channel-link" href={url} target="_blank" rel="noreferrer">{url}</a>
}

function Timestamp({ value }: { value: string }) {
  return <time dateTime={value}>{new Date(value).toLocaleString(document.documentElement.lang)}</time>
}

export function MaterialDialog({ channel, id, t, onClose, onExpired }: Props) {
  const load = useCallback((signal: AbortSignal) => materialDetails(channel, id, signal), [channel, id])

  return (
    <EditorDialog title={t.materialDetails} busy={false} onClose={onClose}>
      <MaterialRead t={t} load={load} onExpired={onExpired}>{item => (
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
        </article>
      )}</MaterialRead>
      <div className="editor-actions"><button className="secondary" onClick={onClose}>{t.close}</button></div>
    </EditorDialog>
  )
}
