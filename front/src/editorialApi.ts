import { request } from './api'

export async function editorialJson<T>(response: Response): Promise<T> {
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

export async function readEditorial<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return editorialJson<T>(response)
}
