import { useCallback, useEffect, useState } from 'react'
import { ApiError, channels, signOut, type Channel } from './api'
import { FeedsPage } from './feeds/FeedsPage'
import { EventsPage } from './events/EventsPage'
import { ChannelList } from './channels/ChannelList'
import { IntegrationKeys } from './integrations/IntegrationKeys'
import { ModelSettings } from './integrations/ModelSettings'
import { MaterialsPage } from './materials/MaterialsPage'
import { SearchPage } from './search/SearchPage'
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
  const [route, setRoute] = useState(() => window.location.hash)
  const showSignIn = useCallback(() => setWorkspace({ view: 'signIn' }), [])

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
    const navigate = () => setRoute(window.location.hash)
    window.addEventListener('hashchange', navigate)
    return () => window.removeEventListener('hashchange', navigate)
  }, [])

  useEffect(() => {
    const restore = (event: PageTransitionEvent) => { if (event.persisted) reload() }
    window.addEventListener('pageshow', restore)
    return () => window.removeEventListener('pageshow', restore)
  }, [])

  function updateChannel(saved: Channel) {
    setWorkspace(current => {
      if (current.view !== 'channels') return current
      const channels = current.channels.some(channel => channel.id === saved.id)
        ? current.channels.map(channel => channel.id === saved.id ? saved : channel)
        : [...current.channels, saved]
      return { view: 'channels', channels }
    })
  }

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

  const match = /^#channels\/(\d+)\/(materials|feeds|search|events(?:\/([1-9]\d*))?)$/.exec(route)
  const selected = workspace.view === 'channels' &&
    workspace.channels.find(channel => String(channel.id) === match?.[1])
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
            <>
              <IntegrationKeys t={t} onExpired={showSignIn} />
              <ModelSettings t={t} onExpired={showSignIn} />
              <button className="secondary" onClick={leave} disabled={signingOut}>{t.signOut}</button>
            </>}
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
      {selected && match?.[2] === 'materials' &&
        <MaterialsPage key={selected.id} channel={selected} t={t} onExpired={showSignIn} />}
      {selected && match?.[2] === 'search' &&
        <SearchPage key={selected.id} channel={selected} t={t} onExpired={showSignIn} />}
      {selected && match?.[2] === 'feeds' &&
        <FeedsPage key={selected.id} channel={selected} t={t} onExpired={showSignIn} />}
      {selected && match?.[2].startsWith('events') &&
        <EventsPage key={selected.id} channel={selected} id={match[3]} t={t} onExpired={showSignIn} />}
      {workspace.view === 'channels' && !selected &&
        <ChannelList channels={workspace.channels} t={t} onSaved={updateChannel} onReload={reload}
          onExpired={showSignIn} />}
    </div>
  )
}
