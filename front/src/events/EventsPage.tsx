import { useCallback, useState } from 'react'
import type { Channel } from '../api'
import { AutomationSettings } from '../channels/AutomationSettings'
import { ReadResult } from '../components/ReadResult'
import type { Messages } from '../copy'
import { eventDetails, eventPath, type EventQueue } from './api'
import { EventList, eventLabels } from './EventList'
import { EventEvidence } from './EventEvidence'
import { DeliveryDialog } from './delivery/DeliveryDialog'
import { DraftDialog } from './drafts/DraftDialog'
import { MergeDialog } from './MergeDialog'
import { EventMaterials } from './EventMaterials'

interface Props {
  channel: Channel
  id?: string
  t: Messages
  onExpired: () => void
}

export function EventsPage({ channel, id, t, onExpired }: Props) {
  const [queue, setQueue] = useState<EventQueue>('')
  const [cursors, setCursors] = useState<string[]>([])

  return (
    <main className="content materials-page">
      {id ? <>
        <a className="channel-link" href={eventPath(channel.id)}>{t.events} · {channel.name}</a>
        <h1>{t.event} #{id}</h1>
        <EventDetails key={id} channel={channel} id={id} t={t} onExpired={onExpired} />
      </> : <>
        <a className="channel-link" href="#channels">{t.channels}</a>
        <div className="list-header">
          <h1>{t.events} · {channel.name}</h1>
          <AutomationSettings task="preparation" channel={channel} t={t} onExpired={onExpired} />
        </div>
        <label className="integration-picker">{t.eventQueue}
          <select value={queue} onChange={e => { setQueue(e.target.value as EventQueue); setCursors([]) }}>
            <option value="">{t.allEvents}</option>
            <option value="review">{t.reviewQueue}</option>
            <option value="unconfirmed">{t.unconfirmedQueue}</option>
          </select>
        </label>
        <EventList channel={channel.id} queue={queue} cursors={cursors} onPage={setCursors}
          t={t} onExpired={onExpired}>{item => (
          <>
            <a className="channel-link" href={eventPath(channel.id, item.id)}>{item.title}</a>
            <p className="field-help">{t.materials} · {item.material_count}</p>
            {item.draft && <p>{t.draft} v{item.draft.version} · {t[item.draft.review_status]}</p>}
            {item.delivery && <p>{t.telegram} v{item.delivery.version} · {t[item.delivery.state]}</p>}
          </>
        )}</EventList>
      </>}
    </main>
  )
}

function EventDetails({ channel, id, t, onExpired }: Props & { id: string }) {
  const [dialog, setDialog] = useState<'draft' | 'delivery' | 'merge'>()
  const [mergedInto, setMergedInto] = useState<string>()
  const [revision, setRevision] = useState(0)
  const load = useCallback((signal: AbortSignal) => eventDetails(channel.id, id, signal), [channel.id, id])
  return (
    <ReadResult key={revision} load={load} onExpired={onExpired} labels={eventLabels(t)}>{event => {
      const target = mergedInto ?? event.merged_into
      if (target) return <>
        <p>{t.mergedInto} <a className="channel-link" href={eventPath(channel.id, target)}>{t.event} #{target}</a></p>
        <button className="secondary" onClick={() => setDialog('draft')}>{t.draftArchive}</button>
        {dialog === 'draft' && <DraftDialog channel={channel.id} id={id} t={t} onExpired={onExpired}
          readOnly onClose={() => setDialog(undefined)} />}
      </>
      return <>
        <div className="channel-actions">
          <button className="secondary" onClick={() => setDialog('draft')}>{t.openDraft}</button>
          <button className="secondary" onClick={() => setDialog('delivery')}>{t.telegramDelivery}</button>
          <button className="secondary" onClick={() => setDialog('merge')}>{t.mergeEvent}</button>
        </div>
        {dialog === 'merge' && <MergeDialog source={id} channel={channel.id} t={t} onExpired={onExpired}
          onMerged={target => { setDialog(undefined); setMergedInto(target) }} onClose={() => setDialog(undefined)} />}
        {dialog === 'delivery' && <DeliveryDialog channel={channel.id} event={id} t={t} onExpired={onExpired}
          onClose={() => setDialog(undefined)} />}
        {dialog === 'draft' && <DraftDialog channel={channel.id} id={id} t={t} onExpired={onExpired}
          onClose={() => setDialog(undefined)} />}
        <EventMaterials channel={channel.id} ids={event.material_ids} t={t} onExpired={onExpired} />
        <EventEvidence channel={channel.id} id={id} t={t} onExpired={onExpired}
          onReload={() => setRevision(n => n + 1)} />
      </>
    }}</ReadResult>
  )
}
