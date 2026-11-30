import { request } from './api'

const integerTextFields = new Set([
  'id', 'event_id', 'merged_into', 'material_id', 'origin_id', 'version', 'attempt_id',
  'chat_id', 'bot_id', 'message_id',
])
const idArrays = new Set(['matching_event_ids', 'material_ids', 'authoritative_material_ids'])

export function validPositiveId(value: string) {
  return /^[1-9]\d{0,18}$/.test(value) && BigInt(value) <= 9223372036854775807n
}

export function positiveInteger(value: string) {
  if (!validPositiveId(value)) throw new Error('Expected a positive 64-bit integer')
  return value
}

export async function editorialJson<T>(response: Response): Promise<T> {
  // Preserve the source digits before converting identifiers and versions to strings.
  return JSON.parse(await response.text(), (key, value, context?: { source?: string }) => {
    if (typeof value === 'number' && !Number.isSafeInteger(value)) {
      if (context?.source) return context.source
      throw new Error('ID exceeds browser integer precision')
    }
    if (integerTextFields.has(key) && typeof value === 'number') return String(value)
    if (idArrays.has(key)) return value.map(String)
    return value
  })
}

export async function readEditorial<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return editorialJson<T>(response)
}
