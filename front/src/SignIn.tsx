import { useState, type FormEvent } from 'react'
import { ApiError, signIn } from './api'
import type { Messages } from './copy'
import pressroom from './assets/herald-press.jpg'

interface Props {
  t: Messages
  onSuccess: () => void
}

export function SignIn({ t, onSuccess }: Props) {
  const [busy, setBusy] = useState(false)
  const [visible, setVisible] = useState(false)
  const [error, setError] = useState<'invalid' | 'limited' | 'unavailable' | null>(null)

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy) return
    const form = event.currentTarget
    const password = new FormData(form).get('password') as string
    setBusy(true)
    setError(null)
    try {
      await signIn(password)
      form.reset()
      onSuccess()
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 401) setError('invalid')
      else if (failure instanceof ApiError && failure.status === 429) setError('limited')
      else setError('unavailable')
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="entry">
      <section className="entry-form" aria-labelledby="heading">
        <div className="section-mark" aria-hidden="true" />
        <h1 id="heading">{t.welcome}</h1>
        <form onSubmit={submit}>
          <label htmlFor="password">{t.password}</label>
          <div className="password-field">
            <input id="password" name="password" type={visible ? 'text' : 'password'} autoComplete="current-password"
              required readOnly={busy} aria-invalid={error === 'invalid'} aria-describedby={error ? 'error' : 'help'}
              onChange={() => setError(null)} />
            <button type="button" className="visibility" aria-pressed={visible}
              aria-label={visible ? t.hide : t.show} onClick={() => setVisible(!visible)}>
              <span className="eye" aria-hidden="true" />
            </button>
          </div>
          {error && <p className="error" role="alert" id="error">{t[error]}</p>}
          <button className="primary" type="submit" disabled={busy}>
            {busy ? t.signingIn : t.signIn}<span aria-hidden="true">→</span>
          </button>
        </form>
        <p className="help" id="help">{t.passwordHelp} <code>make set-owner-password</code>.</p>
      </section>
      <figure className="plate">
        <div className="print"><img src={pressroom} alt="" width="1024" height="852" /></div>
        <figcaption>
          <span>{t.photo}, 1902</span>
          <a href="https://www.loc.gov/item/2004670982/">{t.credit} ↗</a>
        </figcaption>
      </figure>
    </main>
  )
}
