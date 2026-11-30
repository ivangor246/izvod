import { request } from '../api'

export interface SearchHit {
  article_url: string
  title: string
  description: string | null
}

export interface SearchReport {
  inserted: number
  skipped: number
  failed_urls: string[]
}

export async function previewSearch(channel: number, signal: AbortSignal): Promise<SearchHit[]> {
  const response = await request(`channels/${channel}/web-search`, {
    method: 'POST', signal: AbortSignal.any([signal, AbortSignal.timeout(30_000)]),
  })
  return response.json()
}

export async function collectSearch(channel: number, signal: AbortSignal): Promise<SearchReport> {
  // The server can make one search and up to twenty sequential 15-second downloads.
  const response = await request(`channels/${channel}/web-search/collect`, {
    method: 'POST', signal: AbortSignal.any([signal, AbortSignal.timeout(360_000)]),
  })
  return response.json()
}
