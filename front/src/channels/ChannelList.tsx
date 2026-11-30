import { useState } from 'react'
import type { Channel } from '../api'
import type { Messages } from '../copy'
import { eventPath } from '../events/api'
import { EvidencePolicyEditor } from './EvidencePolicyEditor'
import { ChannelEditor } from './ChannelEditor'
import { PublicationEditor } from './PublicationEditor'
import { ScheduleEditor } from './ScheduleEditor'
import { TelegramEditor } from './TelegramEditor'

const settingsEditors = {
  evidence: { component: EvidencePolicyEditor, notice: 'policySaved' },
  publication: { component: PublicationEditor, notice: 'settingsSaved' },
  schedule: { component: ScheduleEditor, notice: 'scheduleSaved' },
  telegram: { component: TelegramEditor, notice: 'destinationSaved' },
} as const

type SettingsKind = keyof typeof settingsEditors
type Notice = (typeof settingsEditors)[SettingsKind]['notice']

interface Props {
  channels: Channel[]
  t: Messages
  onSaved: (channel: Channel) => void
  onExpired: () => void
  onReload: () => void
}

export function ChannelList({ channels, t, onSaved, onExpired, onReload }: Props) {
  type Editor = { kind: 'channel'; channel?: Channel } | { kind: SettingsKind; channel: Channel }
  const [editor, setEditor] = useState<Editor | null>(null)
  const [notice, setNotice] = useState<{ channel: string; message: Notice } | null>(null)

  function open(next: Editor) {
    setNotice(null)
    setEditor(next)
  }

  const settings = editor && editor.kind !== 'channel'
    ? { ...settingsEditors[editor.kind], channel: editor.channel }
    : null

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
              <th scope="col">{t.channel}</th><th scope="col">{t.topic}</th><th scope="col">{t.actions}</th>
            </tr></thead>
            <tbody>{channels.map(channel => (
              <tr key={channel.id}>
                <th scope="row">
                  <button className="channel-link" aria-label={`${t.editChannel}: ${channel.name}`}
                    onClick={() => open({ kind: 'channel', channel })}>{channel.name}</button>
                </th>
                <td>{channel.topic}</td>
                <td><div className="channel-actions">
                  <a className="channel-link" href={`#channels/${channel.id}/materials`}
                    aria-label={`${t.materials}: ${channel.name}`}>{t.materials}</a>
                  <a className="channel-link" href={eventPath(channel.id)}
                    aria-label={`${t.events}: ${channel.name}`}>{t.events}</a>
                  <button className="channel-link" aria-label={`${t.configure} · ${t.publication}: ${channel.name}`}
                    onClick={() => open({ kind: 'publication', channel })}>{t.configure}</button>
                  <button className="channel-link" aria-label={`${t.evidencePolicy}: ${channel.name}`}
                    onClick={() => open({ kind: 'evidence', channel })}>{t.evidencePolicy}</button>
                  <button className="channel-link" aria-label={`${t.schedule}: ${channel.name}`}
                    onClick={() => open({ kind: 'schedule', channel })}>{t.schedule}</button>
                  <button className="channel-link" aria-label={`${t.telegram}: ${channel.name}`}
                    onClick={() => open({ kind: 'telegram', channel })}>{t.telegram}</button>
                </div></td>
              </tr>
            ))}</tbody>
          </table>}
      {editor?.kind === 'channel' && <ChannelEditor channel={editor.channel} t={t}
        onReload={onReload}
        onSaved={saved => { onSaved(saved); setEditor(null) }} onExpired={onExpired} onClose={() => setEditor(null)} />}
      {settings &&
        <settings.component channel={settings.channel} t={t} onExpired={onExpired} onClose={() => setEditor(null)}
          onSaved={() => {
            setNotice({ channel: settings.channel.name, message: settings.notice })
            setEditor(null)
          }} />}
    </main>
  )
}
