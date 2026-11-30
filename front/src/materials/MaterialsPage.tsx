import { useCallback, useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { AutomationSettings } from '../channels/AutomationSettings'
import { ArticleImport } from './ArticleImport'
import { MaterialDialog } from './MaterialDialog'
import { MaterialRead } from './MaterialRead'
import { materials, pageSize } from './api'

interface Props {
  channel: Channel
  t: Messages
  onExpired: () => void
}

export function MaterialsPage({ channel, t, onExpired }: Props) {
  const [cursors, setCursors] = useState<string[]>([])
  const [revision, setRevision] = useState(0)
  const [opened, setOpened] = useState<string>()
  const [reviewOnly, setReviewOnly] = useState(false)
  const before = cursors.at(-1)
  const load = useCallback((signal: AbortSignal) => materials(channel.id, before, reviewOnly, signal),
    [channel.id, before, reviewOnly])

  function refresh() {
    setCursors([])
    setRevision(n => n + 1)
  }

  return (
    <main className="content materials-page">
      <a className="channel-link" href="#channels">{t.channels}</a>
      <div className="list-header">
        <h1>{t.materials} · {channel.name}</h1>
        <div className="channel-actions">
          <a className="channel-link" href={`#channels/${channel.id}/feeds`}>{t.sourceFeeds}</a>
          <a className="channel-link" href={`#channels/${channel.id}/search`}>{t.webSearch}</a>
          <AutomationSettings task="assessment" channel={channel} t={t} onExpired={onExpired} />
          <AutomationSettings task="classification" channel={channel} t={t} onExpired={onExpired} />
        </div>
      </div>
      <ArticleImport channel={channel.id} t={t} onImported={refresh} onOpen={setOpened} onExpired={onExpired} />
      <label className="review-filter">
        <input type="checkbox" checked={reviewOnly} onChange={event => {
          setReviewOnly(event.target.checked)
          setCursors([])
        }} /> {t.reviewOnly}
      </label>
      <MaterialRead key={`${reviewOnly}-${revision}-${before ?? 'first'}`}
        t={t} load={load} onExpired={onExpired}>{items => (
        <>
          {items.length === 0 ? <p className="empty">{reviewOnly ? t.noReview : t.noMaterials}</p> :
            <ul className="material-list">{items.slice(0, pageSize).map(item => (
              <li key={item.id}>
                <button className="channel-link" onClick={() => setOpened(item.id)}>
                  {item.title || item.article_url}
                </button>
                {item.title && <p className="field-help">{item.article_url}</p>}
              </li>
            ))}</ul>}
          {items.length > pageSize && <button className="secondary" onClick={() => {
            setCursors([...cursors, items[pageSize - 1].id])
          }}>{t.nextPage}</button>}
        </>
      )}</MaterialRead>
      {before !== undefined && <button className="secondary" onClick={() => setCursors(cursors.slice(0, -1))}>
        {t.previousPage}
      </button>}
      {opened !== undefined && <MaterialDialog channel={channel.id} id={opened} t={t} onExpired={onExpired}
        onChanged={() => setRevision(n => n + 1)} onClose={() => setOpened(undefined)} />}
    </main>
  )
}
