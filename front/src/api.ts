export interface Channel {
  id: number
  name: string
  topic: string
}

export interface PublicationSettings {
  language: string
  style: string
  max_characters: number
  auto_publish: boolean
}

type PublicationUpdate = Omit<PublicationSettings, 'auto_publish'> & { auto_publish?: boolean }

export class ApiError extends Error {
  constructor(readonly status: number) {
    super(`HTTP ${status}`)
  }
}

async function request(path: string, options?: RequestInit) {
  const response = await fetch(`/api/v1/${path}`, { cache: 'no-store', credentials: 'same-origin', ...options })
  if (!response.ok) throw new ApiError(response.status)
  return response
}

export async function channels(signal: AbortSignal): Promise<Channel[]> {
  const response = await request('channels', { signal })
  return response.json()
}

export async function saveChannel(settings: Pick<Channel, 'name' | 'topic'>, id?: number): Promise<Channel> {
  const response = await request(id === undefined ? 'channels' : `channels/${id}`, {
    signal: AbortSignal.timeout(15_000),
    method: id === undefined ? 'POST' : 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(settings),
  })
  return response.json()
}

export async function publicationSettings(id: number, signal: AbortSignal): Promise<PublicationSettings> {
  const response = await request(`channels/${id}/publication-settings`, {
    signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
  return response.json()
}

export function savePublicationSettings(id: number, settings: PublicationUpdate) {
  return request(`channels/${id}/publication-settings`, {
    signal: AbortSignal.timeout(15_000),
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(settings),
  })
}

export function signIn(password: string) {
  return request('auth/session', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ password }),
  })
}

export function signOut() {
  return request('auth/session', { method: 'DELETE' })
}
