import { useCallback, useId, useState } from 'react'
import { automationSettings, saveAutomationSettings, type AutomationTask, type Channel } from '../api'
import { SettingsDialog } from './SettingsDialog'
import type { Messages } from '../copy'

interface Props {
  task: AutomationTask
  channel: Channel
  t: Messages
  onExpired: () => void
}

export function AutomationSettings({ channel, task, t, onExpired }: Props) {
  const labels = t.automation[task]
  const helpId = useId()
  const load = useCallback((id: number, signal: AbortSignal) => automationSettings(id, task, signal), [task])
  const [open, setOpen] = useState(false)
  const [saved, setSaved] = useState(false)
  return (
    <div>
      <button className="secondary" onClick={() => { setOpen(true); setSaved(false) }}>{labels.title}</button>
      {saved && <p role="status">{labels.saved}</p>}
      {open && <SettingsDialog channel={channel} title={labels.title} t={t} load={load}
        rejection={t.rejectedSettings} onExpired={onExpired} onClose={() => setOpen(false)}
        onSaved={() => { setSaved(true); setOpen(false) }}>
        {({ enabled }, save, saving) => (
          <form onSubmit={event => {
            event.preventDefault()
            const selected = new FormData(event.currentTarget).has('enabled')
            void save(() => saveAutomationSettings(channel.id, task, selected))
          }}>
            <fieldset disabled={saving}>
              <label className="check-field">
                <input type="checkbox" name="enabled" defaultChecked={enabled} aria-describedby={helpId} />
                {labels.enable}
              </label>
              <p id={helpId} className="field-help">{labels.help}</p>
              <div className="editor-actions">
                <button type="button" className="secondary" onClick={() => setOpen(false)}>{t.cancel}</button>
                <button type="submit" className="primary">{saving ? t.saving : t.save}</button>
              </div>
            </fieldset>
          </form>
        )}
      </SettingsDialog>}
    </div>
  )
}
