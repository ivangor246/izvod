import { request } from './api'

const idFields = new Set(['id', 'event_id', 'material_id', 'origin_id'])
const idArrays = new Set(['matching_event_ids', 'material_ids', 'authoritative_material_ids'])

export async function editorialJson<T>(response: Response): Promise<T> {
  // Preserve the source digits before converting ID fields and ID arrays to strings.
  return JSON.parse(await response.text(), (key, value, context?: { source?: string }) => {
    if (typeof value === 'number' && !Number.isSafeInteger(value)) {
      if (context?.source) return context.source
      throw new Error('ID exceeds browser integer precision')
    }
    if (idFields.has(key) && typeof value === 'number') return String(value)
    if (idArrays.has(key)) return value.map(String)
    return value
  })
}

export async function readEditorial<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return editorialJson<T>(response)
}
