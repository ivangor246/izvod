import { useCallback, useId, useState } from 'react'
import { collectionSchedule, saveCollectionSchedule, type Channel, type CollectionSource } from '../api'
import type { Messages } from '../copy'
import { SettingsDialog } from './SettingsDialog'

interface Props {
  channel: Channel
  source: CollectionSource
  t: Messages
  onExpired: () => void
}

export function CollectionSchedule({ channel, source, t, onExpired }: Props) {
  const [open, setOpen] = useState(false)
  const [saved, setSaved] = useState(false)
  const helpId = useId()
  const load = useCallback((id: number, signal: AbortSignal) => collectionSchedule(id, source, signal), [source])
  const title = source === 'rss' ? t.rssSchedule : t.searchSchedule
  return (
    <div>
      <button className="secondary" onClick={() => { setOpen(true); setSaved(false) }}>{title}</button>
      {saved && <p role="status">{source === 'rss' ? t.rssScheduleSaved : t.searchScheduleSaved}</p>}
      {open && <SettingsDialog channel={channel} t={t} title={title} load={load} rejection={t.rejectedSettings}
        onExpired={onExpired} onClose={() => setOpen(false)} onSaved={() => { setOpen(false); setSaved(true) }}>
        {({ interval_minutes }, save, saving) => (
          <form onSubmit={event => {
            event.preventDefault()
            const value = new FormData(event.currentTarget).get('minutes')
            void save(() => saveCollectionSchedule(channel.id, source, value === '' ? null : Number(value)))
          }}>
            <fieldset disabled={saving}>
              <label>{t.intervalMinutes}
                <input type="number" step="1" min="1" max="4294967295" name="minutes"
                  defaultValue={interval_minutes ?? ''} aria-describedby={helpId} />
              </label>
              <p className="field-help" id={helpId}>{source === 'rss' ? t.rssIntervalHelp : t.searchIntervalHelp}</p>
              <div className="editor-actions">
                <button type="button" className="secondary" onClick={() => setOpen(false)}>{t.cancel}</button>
                <button className="primary" type="submit">{saving ? t.saving : t.save}</button>
              </div>
            </fieldset>
          </form>
        )}
      </SettingsDialog>}
    </div>
  )
}
