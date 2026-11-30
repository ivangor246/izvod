import { useCallback, useState } from 'react'
import { EventList } from '../events/EventList'
import type { Messages } from '../copy'
import { eventRepresentative } from './api'
import { MaterialRead } from './MaterialRead'
import { SourceLink } from './SourceLink'

interface CandidateProps {
  channel: number
  event: string
  title?: string
  t: Messages
  onExpired: () => void
  onAttach: () => void
}

export function EventCandidate({ channel, event, title, t, onExpired, onAttach }: CandidateProps) {
  const [open, setOpen] = useState(false)
  const load = useCallback((signal: AbortSignal) => eventRepresentative(channel, event, signal), [channel, event])
  return (
    <details onToggle={e => setOpen(e.currentTarget.open)}>
      <summary>{title || t.event} #{event}</summary>
      {open && <MaterialRead t={t} load={load} onExpired={onExpired}>{item => (
        <>
          <p className="field-help">{t.representative}</p>
          {item.title && <strong>{item.title}</strong>}
          <p><SourceLink url={item.article_url} /></p>
          <button className="secondary" onClick={onAttach}>{t.attachEvent}</button>
        </>
      )}</MaterialRead>}
    </details>
  )
}

interface PickerProps {
  channel: number
  t: Messages
  onExpired: () => void
  onChoose: (id: string) => void
}

export function EventPicker({ channel, t, onExpired, onChoose }: PickerProps) {
  const [open, setOpen] = useState(false)
  const [cursors, setCursors] = useState<string[]>([])
  return (
    <div>
      <button className="secondary" aria-expanded={open} onClick={() => setOpen(value => !value)}>
        {t.chooseSavedEvent}
      </button>
      {open && <EventList channel={channel} queue="" cursors={cursors} onPage={setCursors} t={t} onExpired={onExpired}>
        {item => <EventCandidate channel={channel} event={item.id} title={item.title} t={t} onExpired={onExpired}
          onAttach={() => onChoose(item.id)} />}
      </EventList>}
    </div>
  )
}
