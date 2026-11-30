import { ApiError, request } from '../api'
import { editorialJson, readEditorial } from '../editorialApi'

interface Finding {
  material_id: string
  origin_id: string | null
  role: 'primary' | 'supporting' | 'contradicting' | 'inconclusive'
  article_url: string
}

export interface SavedEvidence {
  report: {
    claim: string
    reason: string
    score: number | null
    provider: string
    model: string
    checked_at: string
    sources: Finding[]
  }
  total_materials: number
  policy_accepted: boolean
  authoritative_material_ids: string[]
}

export async function savedEvidence(channel: number, id: string, signal: AbortSignal) {
  try {
    return await readEditorial<SavedEvidence>(`channels/${channel}/events/${id}/evidence`, signal)
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) return null
    throw failure
  }
}

export async function checkEvidence(channel: number, id: string, signal: AbortSignal) {
  const response = await request(`channels/${channel}/events/${id}/evidence`, {
    method: 'POST',
    signal: AbortSignal.any([signal, AbortSignal.timeout(70_000)]),
  })
  return editorialJson<SavedEvidence>(response)
}
