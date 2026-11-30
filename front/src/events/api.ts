import type { Delivery } from './delivery/api'
import type { DraftSummary } from './drafts/api'
import { request } from '../api'
import { editorialJson, readEditorial } from '../editorialApi'

export type EventQueue = '' | 'review' | 'unconfirmed'

export interface EventSummary {
  id: string
  title: string
  material_count: number
  draft: DraftSummary | null
  delivery: Pick<Delivery, 'version' | 'state'> | null
}

export interface SavedEvent {
  id: string
  material_ids: string[]
  merged_into?: string | null
}

export const eventsPerPage = 20

export function events(channel: number, queue: EventQueue, before: string | undefined, signal: AbortSignal) {
  const query = new URLSearchParams({ limit: String(eventsPerPage + 1) })
  if (queue) query.set('queue', queue)
  if (before) query.set('before_id', before)
  return readEditorial<EventSummary[]>(`channels/${channel}/events?${query}`, signal)
}

export function eventDetails(channel: number, id: string, signal: AbortSignal) {
  return readEditorial<SavedEvent>(`channels/${channel}/events/${id}`, signal)
}

export async function mergeEvent(channel: number, source: string, target: string, signal: AbortSignal) {
  const response = await request(`channels/${channel}/events/${target}/merged-events/${source}`, {
    method: 'PUT', signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
  return editorialJson<{ event_id: string }>(response)
}

export function eventPath(channel: number, id?: string) {
  return `#channels/${channel}/events${id ? '/' + id : ''}`
}
