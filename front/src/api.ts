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

export interface WeeklySlot {
  weekday: number
  time: string
}

export interface PublicationSchedule {
  time_zone: string
  slots: WeeklySlot[]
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

async function loadSettings<T>(path: string, signal: AbortSignal): Promise<T> {
  const response = await request(path, { signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]) })
  return response.json()
}

function putSettings(path: string, settings: object) {
  return request(path, {
    signal: AbortSignal.timeout(15_000),
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(settings),
  })
}

export function publicationSettings(id: number, signal: AbortSignal) {
  return loadSettings<PublicationSettings>(`channels/${id}/publication-settings`, signal)
}

export function savePublicationSettings(id: number, settings: PublicationUpdate) {
  return putSettings(`channels/${id}/publication-settings`, settings)
}

export function publicationSchedule(id: number, signal: AbortSignal) {
  return loadSettings<PublicationSchedule>(`channels/${id}/publication-schedule`, signal)
}

export function savePublicationSchedule(id: number, schedule: PublicationSchedule) {
  return putSettings(`channels/${id}/publication-schedule`, schedule)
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
