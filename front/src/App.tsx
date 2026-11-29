import { useEffect, useState } from 'react'
import { ApiError, channels, signOut, type Channel } from './api'
import { SignIn } from './SignIn'
import { usePreferences, type Theme } from './preferences'
import type { Language } from './copy'

type Workspace =
  | { view: 'loading' | 'signIn' | 'unavailable' }
  | { view: 'channels'; channels: Channel[] }

export function App() {
  const { language, setLanguage, theme, setTheme, t } = usePreferences()
  const [workspace, setWorkspace] = useState<Workspace>({ view: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [signingOut, setSigningOut] = useState(false)

  function reload() {
    setWorkspace({ view: 'loading' })
    setAttempt(value => value + 1)
  }

  useEffect(() => {
    const controller = new AbortController()
    async function open() {
      try {
        const list = await channels(controller.signal)
        if (!controller.signal.aborted) setWorkspace({ view: 'channels', channels: list })
      } catch (failure) {
        if (controller.signal.aborted) return
        const expired = failure instanceof ApiError && failure.status === 401
        setWorkspace({ view: expired ? 'signIn' : 'unavailable' })
      }
    }
    void open()
    return () => controller.abort()
  }, [attempt])

  useEffect(() => {
    const restore = (event: PageTransitionEvent) => { if (event.persisted) reload() }
    window.addEventListener('pageshow', restore)
    return () => window.removeEventListener('pageshow', restore)
  }, [])

  async function leave() {
    setSigningOut(true)
    try {
      await signOut()
      setWorkspace({ view: 'signIn' })
    } catch {
      setWorkspace({ view: 'unavailable' })
    } finally {
      setSigningOut(false)
    }
  }

  return (
    <div className="shell">
      <header className="masthead">
        <div className="wordmark">{t.brand}<i aria-hidden="true" /></div>
        <div className="controls flex flex-wrap items-center">
          <label>
            <span className="sr-only">{t.language}</span>
            <select value={language} onChange={e => setLanguage(e.target.value as Language)}>
              <option value="en" lang="en">English</option><option value="ru" lang="ru">Русский</option>
            </select>
          </label>
          <label>
            <span className="sr-only">{t.theme}</span>
            <select value={theme} onChange={e => setTheme(e.target.value as Theme)}>
              <option value="system">{t.system}</option><option value="light">{t.light}</option>
              <option value="dark">{t.dark}</option>
            </select>
          </label>
          {workspace.view === 'channels' &&
            <button className="secondary" onClick={leave} disabled={signingOut}>{t.signOut}</button>}
        </div>
      </header>
      {workspace.view === 'signIn' && <SignIn t={t} onSuccess={reload} />}
      {workspace.view === 'loading' &&
        <main className="content" aria-busy="true"><p role="status">{t.loading}</p></main>}
      {workspace.view === 'unavailable' &&
        <main className="content">
          <h1>{t.unavailable}</h1>
          <button className="secondary" onClick={reload}>{t.retry}</button>
        </main>}
      {workspace.view === 'channels' &&
        <main className="content">
          <h1>{t.channels}</h1>
          {workspace.channels.length === 0
            ? <div className="empty"><h2>{t.empty}</h2><p>{t.emptyHelp}</p></div>
            : <table>
                <thead><tr><th scope="col">{t.channel}</th><th scope="col">{t.topic}</th></tr></thead>
                <tbody>{workspace.channels.map(channel => (
                  <tr key={channel.id}><th scope="row">{channel.name}</th><td>{channel.topic}</td></tr>
                ))}</tbody>
              </table>}
        </main>}
    </div>
  )
}
