import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, type Channel } from '../api'
import { ReadResult } from '../components/ReadResult'
import type { Messages } from '../copy'
import { changeAuthority, collect, feeds, subscribe, unsubscribe, type Feed } from './api'
import { CollectionSchedule } from './CollectionSchedule'
import { FeedPreview } from './FeedPreview'

interface Props {
  channel: Channel
  t: Messages
  onExpired: () => void
}

export function FeedsPage({ channel, t, onExpired }: Props) {
  const [revision, setRevision] = useState(0)
  const [schedule, setSchedule] = useState(false)
  const [saved, setSaved] = useState(false)
  const load = useCallback((signal: AbortSignal) => feeds(channel.id, signal), [channel.id])
  return (
    <main className="content materials-page">
      <a className="channel-link" href={`#channels/${channel.id}/materials`}>{t.materials} · {channel.name}</a>
      <div className="list-header">
        <h1>{t.sourceFeeds} · {channel.name}</h1>
        <button className="secondary" onClick={() => { setSchedule(true); setSaved(false) }}>{t.rssSchedule}</button>
      </div>
      {saved && <p role="status">{t.rssScheduleSaved}</p>}
      <ReadResult key={revision} load={load} onExpired={onExpired} labels={{
        loading: t.loadingFeed, failed: t.feedListFailed, missing: t.feedMissing, retry: t.retry,
      }}>{initial => <Subscriptions channel={channel} t={t} initial={initial} onExpired={onExpired}
        reload={() => setRevision(n => n + 1)} />}</ReadResult>
      {schedule && <CollectionSchedule channel={channel} t={t} onExpired={onExpired} onClose={() => setSchedule(false)}
        onSaved={() => { setSaved(true); setSchedule(false) }} />}
    </main>
  )
}

type Action = { kind: 'add'; url: string; trust: boolean } | { kind: 'remove' | 'trust' | 'collect'; feed: Feed }
type Issue = 'feedInvalid' | 'feedDuplicate' | 'feedMissing' | 'feedUnavailable' | 'feedUncertain' | 'collectUncertain'

function Subscriptions({ initial, channel, t, onExpired, reload }: Props & { initial: Feed[]; reload: () => void }) {
  const [list, setList] = useState(initial)
  const [preview, setPreview] = useState<Feed>()
  const [issue, setIssue] = useState<Issue>()
  const [result, setResult] = useState<{ url: string; inserted: number }>()
  const [running, setRunning] = useState<Action>()
  const busy = running !== undefined
  const form = useRef<HTMLFormElement>(null)
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function run(action: Action) {
    if (pending.current) return
    if (action.kind === 'remove' && !window.confirm(`${t.confirmUnsubscribe}\n${action.feed.url}`)) return
    const controller = new AbortController()
    const signal = controller.signal
    pending.current = controller
    setIssue(undefined)
    setResult(undefined)
    setRunning(action)
    try {
      switch (action.kind) {
        case 'add': {
          const feed = await subscribe(channel.id, action.url, action.trust, signal)
          if (signal.aborted) return
          setList(current => [...current, feed])
          form.current?.reset()
          break
        }
        case 'trust': {
          const feed = await changeAuthority(channel.id, action.feed, signal)
          if (!signal.aborted) setList(current => current.map(item => item.id === feed.id ? feed : item))
          break
        }
        case 'remove':
          await unsubscribe(channel.id, action.feed.id, signal)
          if (!signal.aborted) setList(current => current.filter(item => item.id !== action.feed.id))
          break
        case 'collect': {
          const { inserted } = await collect(channel.id, action.feed.id, signal)
          if (!signal.aborted) setResult({ url: action.feed.url, inserted })
          break
        }
      }
    } catch (failure) {
      if (signal.aborted) return
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) onExpired()
      else if (code === 404) setIssue('feedMissing')
      else if (code === 409) setIssue('feedDuplicate')
      else if (code === 422 || code === 413) setIssue('feedInvalid')
      else if (code === 502 && action.kind === 'collect') setIssue('feedUnavailable')
      else setIssue(action.kind === 'collect' ? 'collectUncertain' : 'feedUncertain')
    } finally {
      pending.current = null
      if (!signal.aborted) setRunning(undefined)
    }
  }

  return (
    <>
      {issue && <p className="error" role="alert">{t[issue]}</p>}
      {issue && ['feedMissing', 'feedDuplicate', 'feedUncertain'].includes(issue) &&
        <button className="secondary" onClick={reload}>{t.refreshFeeds}</button>}
      {result && <p role="status">{result.url} · {t.insertedMaterials}: {result.inserted}</p>}
      <fieldset disabled={busy || issue === 'feedUncertain' || issue === 'feedMissing'} aria-busy={busy}>
        <form ref={form} className="article-import" onSubmit={e => {
          e.preventDefault()
          const fields = new FormData(e.currentTarget)
          void run({ kind: 'add', url: String(fields.get('url')).trim(), trust: fields.has('trusted') })
        }}>
          <label htmlFor="feed-url">{t.feedUrl}</label>
          <div className="import-fields">
            <input id="feed-url" name="url" type="url" required spellCheck={false} />
            <button className="primary">{t.subscribeFeed}</button>
          </div>
          <label><input name="trusted" type="checkbox" /> {t.authoritativeFeed}</label>
          <p className="field-help">{t.feedTrustHelp}</p>
        </form>
        {list.length === 0 ? <p className="empty">{t.noFeeds}</p> :
          <ul className="material-list">{list.map(feed => (
            <li key={feed.id}>
              <p>{feed.url}</p>
              <div className="channel-actions">
                <label><input type="checkbox" checked={
                  running?.kind === 'trust' && running.feed.id === feed.id
                    ? !running.feed.authoritative : feed.authoritative
                }
                  onChange={() => run({ kind: 'trust', feed })} /> {t.authoritativeFeed}</label>
                <button className="channel-link" onClick={() => setPreview(feed)}>{t.previewFeed}</button>
                <button className="channel-link" onClick={() => run({ kind: 'collect', feed })}>{t.collectFeed}</button>
                <button className="channel-link" onClick={() => run({ kind: 'remove', feed })}>
                  {t.unsubscribeFeed}
                </button>
              </div>
            </li>
          ))}</ul>}
      </fieldset>
      {preview && <FeedPreview channel={channel.id} feed={preview} t={t} onExpired={onExpired}
        onClose={() => setPreview(undefined)} />}
    </>
  )
}
