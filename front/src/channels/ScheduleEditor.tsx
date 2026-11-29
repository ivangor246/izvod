import { useRef, useState, type FormEvent } from 'react'
import { publicationSchedule, savePublicationSchedule, type PublicationSchedule, type WeeklySlot } from '../api'
import type { Messages } from '../copy'
import { SettingsDialog, type SettingsEditorProps } from './SettingsDialog'

interface FormProps {
  initial: PublicationSchedule
  t: Messages
  saving: boolean
  onSave: (schedule: PublicationSchedule) => void
  onClose: () => void
}

function ScheduleForm({ initial, t, saving, onSave, onClose }: FormProps) {
  const [zone, setZone] = useState(initial.time_zone)
  const [rows, setRows] = useState(() => initial.slots.map((slot, key) => ({ ...slot, key })))
  const nextKey = useRef(rows.length)
  const [error, setError] = useState<{ field: string; message: 'zoneRequired' | 'duplicateSlot' | 'invalidTime' }>()

  function update(key: number, changes: Partial<WeeklySlot>) {
    setRows(rows.map(row => row.key === key ? { ...row, ...changes } : row))
    setError(undefined)
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = event.currentTarget
    function reject(field: string, message: NonNullable<typeof error>['message']) {
      setError({ field, message })
      const input = form.elements.namedItem(field)
      if (input instanceof HTMLElement) input.focus()
    }
    const time_zone = zone.trim()
    if (!time_zone) return reject('zone', 'zoneRequired')
    const seen = new Set<string>()
    for (const row of rows) {
      const field = `time-${row.key}`
      if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(row.time)) return reject(field, 'invalidTime')
      const minute = `${row.weekday}-${row.time}`
      if (seen.has(minute)) return reject(field, 'duplicateSlot')
      seen.add(minute)
    }
    onSave({ time_zone, slots: rows.map(({ weekday, time }) => ({ weekday, time })) })
  }

  return (
    <form onSubmit={submit} noValidate aria-busy={saving}>
      <fieldset disabled={saving}>
        <label htmlFor="schedule-zone">{t.zone}</label>
        <input id="schedule-zone" name="zone" required placeholder="Europe/Moscow" value={zone}
          aria-invalid={error?.field === 'zone'}
          aria-describedby={error?.field === 'zone' ? 'schedule-error' : undefined}
          onChange={event => { setZone(event.target.value); setError(undefined) }} />
        {rows.length === 0 && <p className="field-help schedule-empty">{t.noSlots}</p>}
        {rows.map(row => (
          <div className="schedule-row" key={row.key}>
            <label>{t.weekday}
              <select value={row.weekday} onChange={event => update(row.key, { weekday: Number(event.target.value) })}>
                {t.weekdays.map((day, index) => <option key={index} value={index + 1}>{day}</option>)}
              </select>
            </label>
            <label>{t.time}
              <input name={`time-${row.key}`} type="time" step="60" required value={row.time}
                aria-invalid={error?.field === `time-${row.key}`}
                aria-describedby={error?.field === `time-${row.key}` ? 'schedule-error' : undefined}
                onChange={event => update(row.key, { time: event.target.value })} />
            </label>
            <button type="button" className="channel-link"
              aria-label={`${t.removeSlot} · ${t.weekdays[row.weekday - 1]} ${row.time}`}
              onClick={() => { setRows(rows.filter(slot => slot.key !== row.key)); setError(undefined) }}>
              {t.removeSlot}
            </button>
          </div>
        ))}
        <button type="button" className="secondary add-slot" onClick={() => {
          setRows([...rows, { key: nextKey.current++, weekday: 1, time: '' }])
        }}>{t.addSlot}</button>
        {error && <p id="schedule-error" role="alert" className="error">{t[error.message]}</p>}
        <div className="editor-actions">
          <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
          <button type="submit" className="primary">{saving ? t.saving : t.save}</button>
        </div>
      </fieldset>
    </form>
  )
}

export function ScheduleEditor(props: SettingsEditorProps) {
  return (
    <SettingsDialog {...props} title={props.t.schedule} load={publicationSchedule} rejection={props.t.rejectedSchedule}>
      {(schedule, save, saving) => (
        <ScheduleForm initial={schedule} t={props.t} onClose={props.onClose} saving={saving}
          onSave={value => { void save(() => savePublicationSchedule(props.channel.id, value)) }} />
      )}
    </SettingsDialog>
  )
}
