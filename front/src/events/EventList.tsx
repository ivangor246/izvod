import { useCallback, type ReactNode } from 'react'
import { ReadResult } from '../components/ReadResult'
import type { Messages } from '../copy'
import { events, eventsPerPage, type EventQueue, type EventSummary } from './api'

export function eventLabels(t: Messages) {
  return { loading: t.loadingEvents, missing: t.eventMissing, failed: t.eventsFailed, retry: t.retry }
}

interface Props {
  channel: number
  queue: EventQueue
  cursors: string[]
  onPage: (cursors: string[]) => void
  t: Messages
  onExpired: () => void
  children: (item: EventSummary) => ReactNode
}

export function EventList({ channel, queue, cursors, onPage, t, onExpired, children }: Props) {
  const before = cursors.at(-1)
  const load = useCallback((signal: AbortSignal) => events(channel, queue, before, signal), [channel, queue, before])
  return (
    <>
      <ReadResult key={`${queue}/${before ?? ''}`} labels={eventLabels(t)} load={load} onExpired={onExpired}>{items => (
        <>
          {items.length === 0 ? <p className="empty">{queue ? t.emptyQueue : t.noEvents}</p> :
            <ul className="material-list">{items.slice(0, eventsPerPage).map(item =>
              <li key={item.id}>{children(item)}</li>)}</ul>}
          {items.length > eventsPerPage && <button className="secondary"
            onClick={() => onPage([...cursors, items[eventsPerPage - 1].id])}>{t.nextPage}</button>}
        </>
      )}</ReadResult>
      {before && <button className="secondary" onClick={() => onPage(cursors.slice(0, -1))}>{t.previousPage}</button>}
    </>
  )
}
