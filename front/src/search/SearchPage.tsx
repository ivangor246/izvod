import { useEffect, useRef, useState } from 'react'
import { ApiError, type Channel } from '../api'
import { CollectionSchedule } from '../channels/CollectionSchedule'
import type { Messages } from '../copy'
import { SourceLink } from '../materials/SourceLink'
import { collectSearch, previewSearch, type SearchHit, type SearchReport } from './api'

interface Props {
  channel: Channel
  t: Messages
  onExpired: () => void
}

type Operation = 'preview' | 'collect'
type Result = { kind: 'preview'; hits: SearchHit[] } | { kind: 'collection'; report: SearchReport }
type Issue = 'searchKeyMissing' | 'searchUnavailable' | 'searchChannelMissing' | 'previewFailed' | 'collectUncertain'

export function SearchPage({ channel, t, onExpired }: Props) {
  const pending = useRef<AbortController | null>(null)
  const [running, setRunning] = useState<Operation>()
  const [result, setResult] = useState<Result>()
  const [issue, setIssue] = useState<Issue>()
  useEffect(() => () => pending.current?.abort(), [])

  async function run(operation: Operation) {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setRunning(operation)
    setIssue(undefined)
    setResult(undefined)
    try {
      const next: Result = operation === 'preview'
        ? { kind: 'preview', hits: await previewSearch(channel.id, controller.signal) }
        : { kind: 'collection', report: await collectSearch(channel.id, controller.signal) }
      if (!controller.signal.aborted) setResult(next)
    } catch (failure) {
      if (controller.signal.aborted) return
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) onExpired()
      else if (status === 404) setIssue('searchChannelMissing')
      else if (status === 503) setIssue('searchKeyMissing')
      else if (status === 502) setIssue('searchUnavailable')
      else setIssue(operation === 'collect' ? 'collectUncertain' : 'previewFailed')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setRunning(undefined)
    }
  }

  return (
    <main className="content materials-page">
      <a className="channel-link" href={`#channels/${channel.id}/materials`}>{t.materials} · {channel.name}</a>
      <div className="list-header">
        <h1>{t.webSearch} · {channel.name}</h1>
        <CollectionSchedule source="search" channel={channel} t={t} onExpired={onExpired} />
      </div>
      <dl className="material-details"><dt>{t.topic}</dt><dd>{channel.topic}</dd></dl>
      <p className="field-help">{t.searchHelp}</p>
      <fieldset className="channel-actions my-4" disabled={!!running} aria-busy={!!running}>
        <button className="secondary" onClick={() => run('preview')}>{t.previewSearch}</button>
        <button className="secondary" onClick={() => run('collect')}>{t.collectSearch}</button>
      </fieldset>
      {running && <p role="status">{running === 'preview' ? t.searching : t.collectingSearch}</p>}
      {issue && <p className="error" role="alert">{t[issue]}</p>}
      {result?.kind === 'preview' && (result.hits.length === 0 ? <p role="status">{t.searchEmpty}</p> :
        <ul className="material-list">{result.hits.map((hit, i) => (
          <li key={i}>
            <strong>{hit.title}</strong>
            <p><SourceLink url={hit.article_url} /></p>
            {hit.description && <p>{hit.description}</p>}
          </li>
        ))}</ul>)}
      {result?.kind === 'collection' && <>
        <p role="status">
          {t.insertedMaterials}: {result.report.inserted} · {t.skippedMaterials}: {result.report.skipped}
        </p>
        {result.report.failed_urls.length > 0 && <>
          <h2>{t.searchFailedUrls}</h2>
          <ul className="material-list">{result.report.failed_urls.map(url =>
            <li key={url}><SourceLink url={url} /></li>)}</ul>
        </>}
      </>}
    </main>
  )
}
