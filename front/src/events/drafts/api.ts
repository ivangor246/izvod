import { ApiError, request } from '../../api'
import { editorialJson, readEditorial } from '../../editorialApi'
import type { SavedEvidence } from '../evidence'

type ReviewStatus = 'pending' | 'approved' | 'rejected'

export interface DraftSummary {
  version: string
  review_status: ReviewStatus
}

export interface Draft extends DraftSummary {
  text: string
  language: string
  style: string
  max_characters: number
  evidence: SavedEvidence
  provider: string
  model: string
  generated_at: string
  edited_at: string | null
}

export type DraftAction =
  | { kind: 'generate' }
  | { kind: 'edit'; text: string }
  | { kind: 'review'; status: ReviewStatus }

export function draftPath(channel: number, event: string) {
  return `channels/${channel}/events/${event}/draft`
}

export function draftRevision(path: string, version: string, signal: AbortSignal) {
  return readEditorial<Draft>(`${path}?version=${version}`, signal)
}

export async function latestDraft(path: string, signal: AbortSignal) {
  try {
    return await readEditorial<Draft>(path, signal)
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) return null
    throw failure
  }
}

export async function changeDraft(path: string, version: string, action: DraftAction, signal: AbortSignal) {
  // Send the exact integer read from the server, including versions outside the safe JS range.
  if (!/^(0|[1-9]\d*)$/.test(version)) throw new Error('Invalid draft version')
  const fields = action.kind === 'edit' ? `,"text":${JSON.stringify(action.text)}` :
    action.kind === 'review' ? `,"status":${JSON.stringify(action.status)}` : ''
  const response = await request(action.kind === 'review' ? path + '/review' : path, {
    method: action.kind === 'generate' ? 'POST' : 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: `{"expected_version":${version}${fields}}`,
    signal: action.kind === 'generate' ? signal : AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
  if (action.kind === 'review') return readEditorial<Draft>(path, signal)
  return editorialJson<Draft>(response)
}
