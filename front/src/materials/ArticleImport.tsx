import { useEffect, useRef, useState, type FormEvent } from 'react'
import { ApiError } from '../api'
import type { Messages } from '../copy'
import { importArticle } from './api'

interface Props {
  channel: number
  t: Messages
  onImported: () => void
  onOpen: (id: string) => void
  onExpired: () => void
}

function validArticleUrl(value: string) {
  try {
    const url = new URL(value)
    return ['http:', 'https:'].includes(url.protocol) && !url.username && !url.password && !/\p{Cc}/u.test(value)
  } catch {
    return false
  }
}

type ImportIssue = 'articleInvalid' | 'articleUnavailable' | 'materialMissing' | 'importUnknown'

export function ArticleImport({ channel, t, onImported, onOpen, onExpired }: Props) {
  const field = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<{ id: string; created: boolean }>()
  const [issue, setIssue] = useState<ImportIssue>()

  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (busy || !field.current) return
    const url = field.current.value.trim()
    setResult(undefined)
    if (!validArticleUrl(url)) {
      setIssue('articleInvalid')
      field.current.focus()
      return
    }
    setIssue(undefined)
    setBusy(true)
    const controller = new AbortController()
    pending.current = controller
    try {
      const saved = await importArticle(channel, url, controller.signal)
      if (controller.signal.aborted) return
      setResult(saved)
      if (field.current) field.current.value = ''
      onImported()
    } catch (failure) {
      if (controller.signal.aborted) return
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) onExpired()
      else if (code === 422 || code === 413) setIssue('articleInvalid')
      else if (code === 502) setIssue('articleUnavailable')
      else if (code === 404) setIssue('materialMissing')
      else setIssue('importUnknown')
    } finally {
      setBusy(false)
    }
  }

  return (
    <form onSubmit={submit} className="article-import" aria-busy={busy} noValidate>
      <label htmlFor="article-url">{t.articleUrl}</label>
      <div className="import-fields">
        <input id="article-url" ref={field} type="url" required readOnly={busy} spellCheck={false}
          aria-invalid={issue === 'articleInvalid'} aria-describedby={issue ? 'import-error' : undefined}
          onChange={() => { setIssue(undefined); setResult(undefined) }} />
        <button className="primary" disabled={busy}>{busy ? t.importing : t.importArticle}</button>
      </div>
      {issue && <p className="error" id="import-error" role="alert">{t[issue]}</p>}
      {result && <div role="status">{result.created ? t.articleImported : t.articleExists}{' '}
        <button className="channel-link" type="button" onClick={() => onOpen(result.id)}>{t.openMaterial}</button>
      </div>}
    </form>
  )
}
