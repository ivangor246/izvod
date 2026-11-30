import { collectionSchedule, saveCollectionSchedule } from '../api'
import { SettingsDialog, type SettingsEditorProps } from '../channels/SettingsDialog'

export function CollectionSchedule(props: SettingsEditorProps) {
  const { channel, t, onClose } = props
  return (
    <SettingsDialog {...props} title={t.rssSchedule} load={collectionSchedule} rejection={t.rejectedSettings}>
      {({ interval_minutes }, save, saving) => (
        <form onSubmit={event => {
          event.preventDefault()
          const value = new FormData(event.currentTarget).get('minutes')
          void save(() => saveCollectionSchedule(channel.id, value === '' ? null : Number(value)))
        }}>
          <fieldset disabled={saving}>
            <label>{t.intervalMinutes}
              <input type="number" step="1" min="1" max="4294967295" name="minutes"
                defaultValue={interval_minutes ?? ''} aria-describedby="rss-interval-help" />
            </label>
            <p className="field-help" id="rss-interval-help">{t.rssIntervalHelp}</p>
            <div className="editor-actions">
              <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
              <button className="primary" type="submit">{saving ? t.saving : t.save}</button>
            </div>
          </fieldset>
        </form>
      )}
    </SettingsDialog>
  )
}
