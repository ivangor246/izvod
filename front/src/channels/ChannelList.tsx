import { useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { ChannelEditor } from './ChannelEditor'
import { PublicationEditor } from './PublicationEditor'

interface Props {
  channels: Channel[]
  t: Messages
  onSaved: (channel: Channel) => void
  onExpired: () => void
  onReload: () => void
}

export function ChannelList({ channels, t, onSaved, onExpired, onReload }: Props) {
  type Editor = { kind: 'channel'; channel?: Channel } | { kind: 'publication'; channel: Channel }
  const [editor, setEditor] = useState<Editor | null>(null)
  const [savedFor, setSavedFor] = useState<string | null>(null)

  function open(next: Editor) {
    setSavedFor(null)
    setEditor(next)
  }

  return (
    <main className="content">
      <div className="list-header">
        <h1>{t.channels}</h1>
        <button className="primary" onClick={() => open({ kind: 'channel' })}>{t.createChannel}</button>
      </div>
      {savedFor && <p role="status" className="save-notice">{savedFor} · {t.settingsSaved}</p>}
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
                <td><button className="channel-link" aria-label={`${t.configure} · ${t.publication}: ${channel.name}`}
                  onClick={() => open({ kind: 'publication', channel })}>{t.configure}</button></td>
              </tr>
            ))}</tbody>
          </table>}
      {editor?.kind === 'channel' && <ChannelEditor channel={editor.channel} t={t}
        onReload={onReload}
        onSaved={saved => { onSaved(saved); setEditor(null) }} onExpired={onExpired} onClose={() => setEditor(null)} />}
      {editor?.kind === 'publication' && <PublicationEditor channel={editor.channel} t={t} onExpired={onExpired}
        onSaved={() => { setSavedFor(editor.channel.name); setEditor(null) }} onClose={() => setEditor(null)} />}
    </main>
  )
}
