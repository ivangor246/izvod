import { readEditorial } from '../editorialApi'

export type EventQueue = '' | 'review' | 'unconfirmed'

interface EventSummary {
  id: string
  title: string
  material_count: number
  draft: { version: number; review_status: 'pending' | 'approved' | 'rejected' } | null
  delivery: { version: number; state: 'unconfirmed' | 'sent' | 'not_sent' } | null
}

export const eventsPerPage = 20

export function events(channel: number, queue: EventQueue, before: string | undefined, signal: AbortSignal) {
  const query = new URLSearchParams({ limit: String(eventsPerPage + 1) })
  if (queue) query.set('queue', queue)
  if (before) query.set('before_id', before)
  return readEditorial<EventSummary[]>(`channels/${channel}/events?${query}`, signal)
}

export function eventDetails(channel: number, id: string, signal: AbortSignal) {
  return readEditorial<{ id: string; material_ids: string[] }>(`channels/${channel}/events/${id}`, signal)
}

export function eventPath(channel: number, id?: string) {
  return `#channels/${channel}/events${id ? '/' + id : ''}`
}
