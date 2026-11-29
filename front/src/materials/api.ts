import { ApiError, request } from '../api'

export interface Material {
  id: string
  title: string | null
  article_url: string
}

export interface MaterialDetails extends Material {
  body: string | null
  published_at: string | null
  collected_at: string
  feed_urls: string[]
}

export const pageSize = 20

async function materialJson<T>(response: Response): Promise<T> {
  // PostgreSQL material IDs are 64-bit integers. Keep their exact decimal form for URLs and cursors.
  return JSON.parse(await response.text(), (key, value, context?: { source?: string }) => {
    if (key !== 'id' || typeof value !== 'number') return value
    if (context?.source) return context.source
    if (Number.isSafeInteger(value)) return String(value)
    throw new Error('Material ID exceeds browser integer precision')
  })
}

async function read<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return materialJson<T>(response)
}

export function materials(channel: number, before: string | undefined, signal: AbortSignal) {
  const query = new URLSearchParams({ limit: String(pageSize + 1) })
  if (before !== undefined) query.set('before_id', before)
  return read<Material[]>(`channels/${channel}/materials?${query}`, signal)
}

export function materialDetails(channel: number, id: string, signal: AbortSignal) {
  return read<MaterialDetails>(`channels/${channel}/materials/${id}`, signal)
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
