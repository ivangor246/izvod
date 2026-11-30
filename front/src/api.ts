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

export interface TelegramDestination {
  chat_id: number
  title: string
  bot_id: number
  verified_at: string
}

type PublicationUpdate = Omit<PublicationSettings, 'auto_publish'> & { auto_publish?: boolean }

export class ApiError extends Error {
  constructor(readonly status: number) {
    super(`HTTP ${status}`)
  }
}

export async function request(path: string, options?: RequestInit) {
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

function putSettings(path: string, settings: object, timeoutMs = 15_000) {
  return request(path, {
    signal: AbortSignal.timeout(timeoutMs),
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(settings),
  })
}

export type EvidencePolicy =
  | { mode: 'primary_or_corroborated' | 'two_independent_sources' }
  | { mode: 'minimum_score'; percent: number }

export function evidencePolicy(id: number, signal: AbortSignal) {
  return loadSettings<EvidencePolicy>(`channels/${id}/evidence-policy`, signal)
}

export function saveEvidencePolicy(id: number, policy: EvidencePolicy) {
  return putSettings(`channels/${id}/evidence-policy`, policy)
}

export type AutomationTask = 'assessment' | 'classification' | 'preparation'

export function automationSettings(id: number, task: AutomationTask, signal: AbortSignal) {
  return loadSettings<{ enabled: boolean }>(`channels/${id}/${task}-settings`, signal)
}

export function saveAutomationSettings(id: number, task: AutomationTask, enabled: boolean) {
  return putSettings(`channels/${id}/${task}-settings`, { enabled })
}

export function publicationSettings(id: number, signal: AbortSignal) {
  return loadSettings<PublicationSettings>(`channels/${id}/publication-settings`, signal)
}

export function savePublicationSettings(id: number, settings: PublicationUpdate) {
  return putSettings(`channels/${id}/publication-settings`, settings)
}

export type CollectionSource = 'rss' | 'search'

function collectionSchedulePath(id: number, source: CollectionSource) {
  return `channels/${id}/${source === 'rss' ? 'collection-schedule' : 'web-search/schedule'}`
}

export function collectionSchedule(id: number, source: CollectionSource, signal: AbortSignal) {
  return loadSettings<{ interval_minutes: number | null }>(collectionSchedulePath(id, source), signal)
}

export function saveCollectionSchedule(id: number, source: CollectionSource, minutes: number | null) {
  return putSettings(collectionSchedulePath(id, source), { interval_minutes: minutes })
}

export function publicationSchedule(id: number, signal: AbortSignal) {
  return loadSettings<PublicationSchedule>(`channels/${id}/publication-schedule`, signal)
}

export function savePublicationSchedule(id: number, schedule: PublicationSchedule) {
  return putSettings(`channels/${id}/publication-schedule`, schedule)
}

export function telegramDestination(id: number, signal: AbortSignal) {
  return loadSettings<{ destination: TelegramDestination | null }>(`channels/${id}/telegram-destination`, signal)
}

export function linkTelegramDestination(id: number, chat: string | number) {
  // Verification can make three consecutive 15-second Telegram requests.
  return putSettings(`channels/${id}/telegram-destination`, { chat_id: chat }, 60_000)
}

export function unlinkTelegramDestination(id: number) {
  return request(`channels/${id}/telegram-destination`, { method: 'DELETE', signal: AbortSignal.timeout(15_000) })
}

const cloudProviders = {
  openai: 'OpenAI',
  anthropic: 'Anthropic',
  deepseek: 'DeepSeek',
  yandex: 'Yandex AI Studio',
} as const

export const modelProviders = { ...cloudProviders, ollama: 'Ollama' }
export type ModelProvider = keyof typeof modelProviders
export interface ModelSelection {
  provider: ModelProvider
  model: string
}

export function modelSelection(signal: AbortSignal) {
  return loadSettings<ModelSelection | null>('settings/model', signal)
}

export async function saveModel(selection: ModelSelection): Promise<ModelSelection> {
  const response = await putSettings('settings/model', selection)
  return response.json()
}

export function clearModel() {
  return request('settings/model', { method: 'DELETE', signal: AbortSignal.timeout(15_000) })
}

export function probeModel() {
  // Allow the server's 60-second probe to finish.
  return request('settings/model/test', { method: 'POST', signal: AbortSignal.timeout(70_000) })
}

export const integrations = { telegram: 'Telegram', 'brave-search': 'Brave Search', ...cloudProviders }
export type Integration = keyof typeof integrations

export function credentialStatus(integration: Integration, signal: AbortSignal) {
  return loadSettings<{ configured: boolean }>(`integrations/${integration}/credential`, signal)
}

export function saveCredential(integration: Integration, key: string) {
  return putSettings(`integrations/${integration}/credential`, { api_key: key })
}

export function removeCredential(integration: Integration) {
  return request(`integrations/${integration}/credential`, { method: 'DELETE', signal: AbortSignal.timeout(15_000) })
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
