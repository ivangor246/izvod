import { useCallback } from 'react'
import { EditorDialog } from '../components/EditorDialog'
import { ReadResult } from '../components/ReadResult'
import { Timestamp } from '../components/Timestamp'
import type { Messages } from '../copy'
import { SourceLink } from '../materials/SourceLink'
import { entries, type Feed } from './api'

interface Props {
  channel: number
  feed: Feed
  t: Messages
  onExpired: () => void
  onClose: () => void
}

export function FeedPreview({ channel, feed, t, onExpired, onClose }: Props) {
  const load = useCallback((signal: AbortSignal) => entries(channel, feed.id, signal), [channel, feed.id])
  return (
    <EditorDialog title={t.previewFeed} busy={false} onClose={onClose}>
      <p className="material-details">{feed.url}</p>
      <ReadResult load={load} onExpired={onExpired} labels={{
        loading: t.loadingFeed, failed: t.feedUnavailable, missing: t.feedMissing, retry: t.retry,
      }}>{items => items.length === 0 ? <p className="empty">{t.feedEmpty}</p> :
        <ul className="material-list">{items.map((item, i) => (
          <li className="material-details" key={i}>
            {item.title && <h3>{item.title}</h3>}
            <SourceLink url={item.article_url} />
            {item.published_at && <p><Timestamp value={item.published_at} /></p>}
            {item.body && <details><summary>{t.sourceBody}</summary><pre>{item.body}</pre></details>}
          </li>
        ))}</ul>}</ReadResult>
      <div className="editor-actions"><button className="secondary" onClick={onClose}>{t.close}</button></div>
    </EditorDialog>
  )
}
