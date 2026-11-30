import { request } from '../api'

export interface Feed {
  id: number
  url: string
  authoritative: boolean
}

export interface Entry {
  article_url: string
  title: string | null
  body: string | null
  published_at: string | null
}

async function feedRequest(channel: number, path: string, signal: AbortSignal, method = 'GET', body?: object) {
  return request(`channels/${channel}/rss-sources${path}`, {
    method, signal: AbortSignal.any([signal, AbortSignal.timeout(path.endsWith('/entries') ? 30_000 : 15_000)]),
    headers: body && { 'Content-Type': 'application/json' }, body: body && JSON.stringify(body),
  })
}

export async function feeds(channel: number, signal: AbortSignal): Promise<Feed[]> {
  return (await feedRequest(channel, '', signal)).json()
}

export async function subscribe(channel: number, url: string, authoritative: boolean, signal: AbortSignal) {
  const response = await feedRequest(channel, '', signal, 'POST', { url, authoritative })
  return response.json() as Promise<Feed>
}

export async function changeAuthority(channel: number, feed: Feed, signal: AbortSignal): Promise<Feed> {
  const body = { authoritative: !feed.authoritative }
  return (await feedRequest(channel, `/${feed.id}/authority`, signal, 'PUT', body)).json()
}

export function unsubscribe(channel: number, id: number, signal: AbortSignal) {
  return feedRequest(channel, `/${id}`, signal, 'DELETE')
}

export async function entries(channel: number, id: number, signal: AbortSignal): Promise<Entry[]> {
  return (await feedRequest(channel, `/${id}/entries`, signal)).json()
}

export async function collect(channel: number, id: number, signal: AbortSignal): Promise<{ inserted: number }> {
  return (await feedRequest(channel, `/${id}/entries`, signal, 'POST')).json()
}
