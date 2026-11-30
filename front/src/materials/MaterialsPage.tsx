import { useCallback, useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { AutomationSettings } from '../channels/AutomationSettings'
import { ArticleImport } from './ArticleImport'
import { MaterialDialog } from './MaterialDialog'
import { MaterialRead } from './MaterialRead'
import { GroupingDialog } from './grouping/GroupingDialog'
import { maxGroupMaterials } from './grouping/api'
import { materials, pageSize, type Material } from './api'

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
  const [selected, setSelected] = useState<Material[]>([])
  const [grouping, setGrouping] = useState(false)
  const selectedIds = new Set(selected.map(item => item.id))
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
      <div className="channel-actions my-4">
        <button className="secondary" disabled={selected.length === 0} onClick={() => setGrouping(true)}>
          {t.groupMaterials} ({selected.length}/{maxGroupMaterials})
        </button>
        {selected.length > 0 && <button className="channel-link" onClick={() => setSelected([])}>
          {t.clearSelection}
        </button>}
      </div>
      <MaterialRead key={`${reviewOnly}-${revision}-${before ?? 'first'}`}
        t={t} load={load} onExpired={onExpired}>{items => (
        <>
          {items.length === 0 ? <p className="empty">{reviewOnly ? t.noReview : t.noMaterials}</p> :
            <ul className="material-list">{items.slice(0, pageSize).map(item => (
              <li key={item.id}>
                <input className="me-2" type="checkbox" checked={selectedIds.has(item.id)}
                  aria-label={`${t.selectMaterial} · ${item.title || item.article_url} · #${item.id}`}
                  disabled={selected.length >= maxGroupMaterials && !selectedIds.has(item.id)}
                  onChange={e => {
                    const checked = e.target.checked
                    setSelected(current => checked ? [...current, item] : current.filter(entry => entry.id !== item.id))
                  }} />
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
      {grouping && <GroupingDialog channel={channel.id} t={t} selected={selected} onExpired={onExpired}
        onClose={() => setGrouping(false)} onRefresh={() => {
          setGrouping(false)
          setSelected([])
          setRevision(n => n + 1)
        }} />}
      {opened !== undefined && <MaterialDialog channel={channel.id} id={opened} t={t} onExpired={onExpired}
        onChanged={() => setRevision(n => n + 1)} onClose={() => setOpened(undefined)} />}
    </main>
  )
}
