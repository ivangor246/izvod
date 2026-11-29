import { ApiError, request } from '../api'

export interface Material {
  id: string
  title: string | null
  article_url: string
  event_id: string | null
  classification_review_required: boolean
  matching_event_ids: string[]
}

export interface MaterialDetails extends Material {
  body: string | null
  published_at: string | null
  collected_at: string
  feed_urls: string[]
}

export const pageSize = 20

async function materialJson<T>(response: Response): Promise<T> {
  // Preserve the source digits before converting ID fields and ID arrays to strings.
  return JSON.parse(await response.text(), (key, value, context?: { source?: string }) => {
    if (typeof value === 'number' && !Number.isSafeInteger(value)) {
      if (context?.source) return context.source
      throw new Error('ID exceeds browser integer precision')
    }
    if ((key === 'id' || key === 'event_id') && typeof value === 'number') return String(value)
    if (key === 'matching_event_ids' || key === 'material_ids') return value.map(String)
    return value
  })
}

async function read<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return materialJson<T>(response)
}

export function materials(channel: number, before: string | undefined, reviewOnly: boolean, signal: AbortSignal) {
  const query = new URLSearchParams({ limit: String(pageSize + 1) })
  if (before !== undefined) query.set('before_id', before)
  if (reviewOnly) query.set('queue', 'classification_review')
  return read<Material[]>(`channels/${channel}/materials?${query}`, signal)
}

export function materialDetails(channel: number, id: string, signal: AbortSignal) {
  return read<MaterialDetails>(`channels/${channel}/materials/${id}`, signal)
}

export function classifyMaterial(channel: number, id: string, signal: AbortSignal) {
  return request(`channels/${channel}/materials/${id}/classify`, {
    method: 'POST',
    signal: AbortSignal.any([signal, AbortSignal.timeout(70_000)]),
  })
}

export function attachMaterial(channel: number, id: string, event: string, signal: AbortSignal) {
  return request(`channels/${channel}/events/${event}/materials/${id}`, {
    method: 'PUT',
    signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
}

export function createMaterialEvent(channel: number, id: string, signal: AbortSignal) {
  // The endpoint expects a JSON integer, even for IDs beyond JavaScript's safe integer range.
  if (!/^[1-9]\d*$/.test(id)) throw new Error('Invalid material ID')
  return request(`channels/${channel}/events`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: `{"groups":[[${id}]]}`,
    signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
}

export async function eventRepresentative(channel: number, event: string, signal: AbortSignal) {
  const membership = await read<{ material_ids: string[] }>(`channels/${channel}/events/${event}`, signal)
  const id = membership.material_ids.at(-1)
  if (!id) throw new Error('Event has no materials')
  return materialDetails(channel, id, signal)
}

type Rating = 'low' | 'medium' | 'high' | 'unknown'

export interface SavedAssessment {
  topic: string
  provider: string
  model: string
  assessed_at: string
  result: { relevance: Rating; timeliness: Rating; interest: Rating; reason: string }
}

export async function savedAssessment(channel: number, id: string, signal: AbortSignal) {
  try {
    return await read<SavedAssessment>(`channels/${channel}/materials/${id}/assessment`, signal)
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) return null
    throw failure
  }
}

export function assessMaterial(channel: number, id: string, signal: AbortSignal) {
  return request(`channels/${channel}/materials/${id}/assessment`, {
    method: 'POST',
    signal: AbortSignal.any([signal, AbortSignal.timeout(70_000)]),
  })
}

export async function importArticle(channel: number, url: string, signal: AbortSignal) {
  const response = await request(`channels/${channel}/materials`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ article_url: url }),
    signal: AbortSignal.any([signal, AbortSignal.timeout(30_000)]),
  })
  const { id } = await materialJson<{ id: string }>(response)
  return { id, created: response.status === 201 }
}
