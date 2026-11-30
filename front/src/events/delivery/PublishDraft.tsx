import { useCallback } from 'react'
import { telegramDestination, type TelegramDestination } from '../../api'
import { ReadResult } from '../../components/ReadResult'
import type { Messages } from '../../copy'
import { draftPath, latestDraft } from '../drafts/api'

interface Props {
  channel: number
  event: string
  t: Messages
  onExpired: () => void
  publish: (version: string, destination: TelegramDestination) => void
}

export function PublishDraft({ channel, event, t, onExpired, publish }: Props) {
  const load = useCallback(async (signal: AbortSignal) => {
    const draft = await latestDraft(draftPath(channel, event), signal)
    const destination = draft?.review_status === 'approved'
      ? (await telegramDestination(channel, signal)).destination : null
    return { draft, destination }
  }, [channel, event])
  return (
    <ReadResult load={load} onExpired={onExpired} labels={{
      loading: t.loadingDelivery, failed: t.deliveryReadFailed, missing: t.eventMissing, retry: t.retry,
    }}>{({ draft, destination }) => {
      if (!draft) return <p>{t.noDraft}</p>
      return <>
        <h3>{t.draft} v{draft.version} · {t[draft.review_status]}</h3>
        <p className="draft-text" dir="auto">{draft.text}</p>
        {draft.review_status !== 'approved' ? <p>{t.deliveryNeedsApproval}</p> : destination ? <>
          <p>{t.linkedChannel} · {destination.title} ({destination.chat_id})</p>
          <button className="secondary" onClick={() => publish(draft.version, destination)}>
            {t.publishVersion} v{draft.version}
          </button>
        </> : <p>{t.noDestination}</p>}
      </>
    }}</ReadResult>
  )
}
