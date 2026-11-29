import { useState } from 'react'
import { assessmentSettings, saveAssessmentSettings, type Channel } from '../api'
import { SettingsDialog } from '../channels/SettingsDialog'
import type { Messages } from '../copy'

interface Props {
  channel: Channel
  t: Messages
  onExpired: () => void
}

export function AssessmentSettings({ channel, t, onExpired }: Props) {
  const [open, setOpen] = useState(false)
  const [saved, setSaved] = useState(false)
  return (
    <div>
      <button className="secondary" onClick={() => { setOpen(true); setSaved(false) }}>{t.autoAssess}</button>
      {saved && <p role="status">{t.assessmentSettingsSaved}</p>}
      {open && <SettingsDialog channel={channel} title={t.autoAssess} t={t} load={assessmentSettings}
        rejection={t.rejectedSettings} onExpired={onExpired} onClose={() => setOpen(false)}
        onSaved={() => { setSaved(true); setOpen(false) }}>
        {({ enabled }, save, saving) => (
          <form onSubmit={event => {
            event.preventDefault()
            const selected = new FormData(event.currentTarget).has('enabled')
            void save(() => saveAssessmentSettings(channel.id, selected))
          }}>
            <fieldset disabled={saving}>
              <label className="check-field">
                <input type="checkbox" name="enabled" defaultChecked={enabled} aria-describedby="auto-assess-help" />
                {t.enableAssessment}
              </label>
              <p id="auto-assess-help" className="field-help">{t.autoAssessHelp}</p>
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
