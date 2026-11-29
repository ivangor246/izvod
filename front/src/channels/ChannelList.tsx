import { useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { ChannelEditor } from './ChannelEditor'
import { PublicationEditor } from './PublicationEditor'
import { ScheduleEditor } from './ScheduleEditor'

interface Props {
  channels: Channel[]
  t: Messages
  onSaved: (channel: Channel) => void
  onExpired: () => void
  onReload: () => void
}

export function ChannelList({ channels, t, onSaved, onExpired, onReload }: Props) {
  type Editor = { kind: 'channel'; channel?: Channel } | { kind: 'publication' | 'schedule'; channel: Channel }
  const [editor, setEditor] = useState<Editor | null>(null)
  const [notice, setNotice] = useState<{ channel: string; message: 'settingsSaved' | 'scheduleSaved' } | null>(null)

  function open(next: Editor) {
    setNotice(null)
    setEditor(next)
  }

  const SettingsEditor = editor?.kind === 'schedule' ? ScheduleEditor : PublicationEditor

  return (
    <main className="content">
      <div className="list-header">
        <h1>{t.channels}</h1>
        <button className="primary" onClick={() => open({ kind: 'channel' })}>{t.createChannel}</button>
      </div>
      {notice && <p role="status" className="save-notice">{notice.channel} · {t[notice.message]}</p>}
      {channels.length === 0
        ? <div className="empty"><h2>{t.empty}</h2><p>{t.emptyHelp}</p></div>
        : <table>
            <thead><tr>
              <th scope="col">{t.channel}</th><th scope="col">{t.topic}</th><th scope="col">{t.publication}</th>
            </tr></thead>
            <tbody>{channels.map(channel => (
              <tr key={channel.id}>
                <th scope="row">
                  <button className="channel-link" aria-label={`${t.editChannel}: ${channel.name}`}
                    onClick={() => open({ kind: 'channel', channel })}>{channel.name}</button>
                </th>
                <td>{channel.topic}</td>
                <td><div className="channel-actions">
                  <button className="channel-link" aria-label={`${t.configure} · ${t.publication}: ${channel.name}`}
                    onClick={() => open({ kind: 'publication', channel })}>{t.configure}</button>
                  <button className="channel-link" aria-label={`${t.schedule}: ${channel.name}`}
                    onClick={() => open({ kind: 'schedule', channel })}>{t.schedule}</button>
                </div></td>
              </tr>
            ))}</tbody>
          </table>}
      {editor?.kind === 'channel' && <ChannelEditor channel={editor.channel} t={t}
        onReload={onReload}
        onSaved={saved => { onSaved(saved); setEditor(null) }} onExpired={onExpired} onClose={() => setEditor(null)} />}
      {editor && editor.kind !== 'channel' &&
        <SettingsEditor channel={editor.channel} t={t} onExpired={onExpired} onClose={() => setEditor(null)}
          onSaved={() => {
            const message = editor.kind === 'schedule' ? 'scheduleSaved' : 'settingsSaved'
            setNotice({ channel: editor.channel.name, message })
            setEditor(null)
          }} />}
    </main>
  )
}
