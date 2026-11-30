import { useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api'
import { EditorDialog } from '../../components/EditorDialog'
import type { Messages } from '../../copy'
import { editorialJson } from '../../editorialApi'
import { eventPath, type SavedEvent } from '../../events/api'
import { SourceLink } from '../SourceLink'
import type { Material } from '../api'
import { previewGroups, saveGroups } from './api'

interface Props {
  channel: number
  selected: Material[]
  t: Messages
  onClose: () => void
  onRefresh: () => void
  onExpired: () => void
}

type Issue = 'probeMissing' | 'probeKey' | 'probeInvalid' | 'groupPreviewFailed' | 'groupSaveUnknown' |
  'groupConflict' | 'materialMissing' | 'groupInvalid' | 'modelTimeout'

export function GroupingDialog({ channel, selected, t, onClose, onRefresh, onExpired }: Props) {
  const [slots, setSlots] = useState(() => selected.map((_, i) => i))
  const [saved, setSaved] = useState<SavedEvent[]>()
  const [issue, setIssue] = useState<Issue>()
  const [running, setRunning] = useState<'preview' | 'save'>()
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  const groups = selected.map((_, slot) => selected.filter((_, i) => slots[i] === slot).map(item => item.id))
    .filter(group => group.length)
  const conflict = issue === 'groupConflict' || issue === 'materialMissing'
  const uncertain = issue === 'groupSaveUnknown'

  async function run(operation: 'preview' | 'save') {
    if (pending.current) return
    const controller = new AbortController()
    pending.current = controller
    setRunning(operation)
    setIssue(undefined)
    try {
      if (operation === 'preview') {
        const proposed = await previewGroups(channel, selected.map(item => item.id), controller.signal)
        if (!controller.signal.aborted) setSlots(selected.map(item => proposed.findIndex(g => g.includes(item.id))))
      } else {
        const response = await saveGroups(channel, groups, controller.signal)
        const events = await editorialJson<SavedEvent[]>(response)
        if (!controller.signal.aborted) setSaved(events)
      }
    } catch (failure) {
      if (controller.signal.aborted) return
      const code = failure instanceof ApiError ? failure.status : 0
      if (code === 401) onExpired()
      else if (code === 404) setIssue('materialMissing')
      else if (operation === 'save') {
        setIssue(code === 409 ? 'groupConflict' : code === 422 ? 'groupInvalid' : 'groupSaveUnknown')
      } else if (code === 409) setIssue('probeMissing')
      else if (code === 422) setIssue('probeInvalid')
      else if (code === 504) setIssue('modelTimeout')
      else if (code === 503) setIssue('probeKey')
      else setIssue('groupPreviewFailed')
    } finally {
      pending.current = null
      if (!controller.signal.aborted) setRunning(undefined)
    }
  }

  const close = saved || conflict || uncertain ? onRefresh : onClose
  return (
    <EditorDialog title={t.groupMaterials} busy={!!running} onClose={close}>
      {saved ? <>
        <p role="status">{t.groupsSaved}</p>
        <ul className="material-list">{saved.map(event => (
          <li key={event.id}>
            <a className="channel-link" href={eventPath(channel, event.id)}>{t.event} #{event.id}</a>
            <p>{selected.filter(item => event.material_ids.includes(item.id))
              .map(item => item.title || item.article_url).join(' · ')}</p>
          </li>
        ))}</ul>
      </> : <>
        <p>{t.groupHelp}</p>
        <fieldset disabled={!!running || uncertain || conflict}>
          {selected.map((item, i) => (
            <div className="material-details" key={item.id}>
              <label className="integration-picker">
                {item.title || item.article_url} · #{item.id}
                <select value={slots[i]} onChange={e => {
                  const slot = Number(e.target.value)
                  setSlots(current => current.map((old, index) => index === i ? slot : old))
                  setIssue(undefined)
                }}>
                  {selected.map((_, n) => <option value={n} key={n}>{t.group} {n + 1}</option>)}
                </select>
              </label>
              <SourceLink url={item.article_url} />
              {item.event_id && <p>{t.event} #{item.event_id}</p>}
            </div>
          ))}
          {selected.length > 1 && <button className="secondary" onClick={() => run('preview')}>
            {t.suggestGroups}
          </button>}
        </fieldset>
        {issue && <p className="error" role="alert">{t[issue]}</p>}
        {running && <p role="status">{running === 'preview' ? t.grouping : t.saving}</p>}
      </>}
      <div className="editor-actions">
        <button className="secondary" disabled={!!running} onClick={close}>
          {conflict ? t.refreshMaterials : t.close}
        </button>
        {!saved && !conflict && <button className="primary" disabled={!!running} onClick={() => run('save')}>
          {uncertain ? t.retryGroupSave : t.saveGroups} ({groups.length})
        </button>}
      </div>
    </EditorDialog>
  )
}
