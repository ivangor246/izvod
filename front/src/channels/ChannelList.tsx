import { useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { ChannelEditor } from './ChannelEditor'

interface Props {
  channels: Channel[]
  t: Messages
  onSaved: (channel: Channel) => void
  onExpired: () => void
  onReload: () => void
}

export function ChannelList({ channels, t, onSaved, onExpired, onReload }: Props) {
  const [editor, setEditor] = useState<Channel | 'create' | null>(null)

  return (
    <main className="content">
      <div className="list-header">
        <h1>{t.channels}</h1>
        <button className="primary" onClick={() => setEditor('create')}>{t.createChannel}</button>
      </div>
      {channels.length === 0
        ? <div className="empty"><h2>{t.empty}</h2><p>{t.emptyHelp}</p></div>
        : <table>
            <thead><tr><th scope="col">{t.channel}</th><th scope="col">{t.topic}</th></tr></thead>
            <tbody>{channels.map(channel => (
              <tr key={channel.id}>
                <th scope="row">
                  <button className="channel-link" aria-label={`${t.editChannel}: ${channel.name}`}
                    onClick={() => setEditor(channel)}>{channel.name}</button>
                </th>
                <td>{channel.topic}</td>
              </tr>
            ))}</tbody>
          </table>}
      {editor !== null && <ChannelEditor channel={editor === 'create' ? undefined : editor} t={t}
        onReload={onReload}
        onSaved={saved => { onSaved(saved); setEditor(null) }} onExpired={onExpired} onClose={() => setEditor(null)} />}
    </main>
  )
}
