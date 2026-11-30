import { useEffect, useState, type FormEvent } from 'react'
import {
  ApiError, clearModel, modelProviders, modelSelection, probeModel, saveModel, type ModelProvider, type ModelSelection,
} from '../api'
import { EditorDialog } from '../components/EditorDialog'
import type { Messages } from '../copy'

interface Props {
  t: Messages
  onExpired: () => void
}

type View = { phase: 'loading' | 'failed' | 'uncertain' } | { phase: 'ready'; saved: ModelSelection | null }
type Operation = 'save' | 'clear' | 'probe'
type Feedback = 'modelSaved' | 'modelCleared' | 'probeOk'
type Issue = 'modelTimeout' | 'invalidModel' | 'oversizedModel' | 'probeFailed' | 'probeKey'
  | 'probeInvalid' | 'probeMissing'

export function ModelSettings(props: Props) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button className="secondary" onClick={() => setOpen(true)}>{props.t.aiModel}</button>
      {open && <ModelDialog {...props} onClose={() => setOpen(false)} />}
    </>
  )
}

function ModelDialog({ t, onExpired, onClose }: Props & { onClose: () => void }) {
  const [view, setView] = useState<View>({ phase: 'loading' })
  const [attempt, setAttempt] = useState(0)
  const [provider, setProvider] = useState<ModelProvider | ''>('')
  const [model, setModel] = useState('')
  const [operation, setOperation] = useState<Operation | null>(null)
  const [feedback, setFeedback] = useState<Feedback>()
  const [issue, setIssue] = useState<Issue>()

  function accept(saved: ModelSelection | null) {
    setView({ phase: 'ready', saved })
    setProvider(saved?.provider ?? '')
    setModel(saved?.model ?? '')
  }

  useEffect(() => {
    const controller = new AbortController()
    async function load() {
      try {
        const saved = await modelSelection(controller.signal)
        if (!controller.signal.aborted) accept(saved)
      } catch (failure) {
        if (controller.signal.aborted) return
        if (failure instanceof ApiError && failure.status === 401) onExpired()
        else setView({ phase: 'failed' })
      }
    }
    void load()
    return () => controller.abort()
  }, [attempt, onExpired])

  async function change(selection: ModelSelection | null) {
    if (view.phase !== 'ready' || operation) return
    setIssue(undefined)
    setFeedback(undefined)
    setOperation(selection ? 'save' : 'clear')
    try {
      if (selection) {
        accept(await saveModel(selection))
        setFeedback('modelSaved')
      } else {
        await clearModel()
        accept(null)
        setFeedback('modelCleared')
      }
    } catch (failure) {
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) onExpired()
      else if (status === 422) setIssue('invalidModel')
      else if (status === 413) setIssue('oversizedModel')
      else setView({ phase: 'uncertain' })
    } finally {
      setOperation(null)
    }
  }

  async function testSaved() {
    if (!matchesSaved || operation) return
    setIssue(undefined)
    setFeedback(undefined)
    setOperation('probe')
    try {
      await probeModel()
      setFeedback('probeOk')
    } catch (failure) {
      const status = failure instanceof ApiError ? failure.status : 0
      if (status === 401) onExpired()
      else if (status === 409) {
        accept(null)
        setIssue('probeMissing')
      } else if (status === 503) setIssue('probeKey')
      else if (status === 504) setIssue('modelTimeout')
      else if (status === 422) setIssue('probeInvalid')
      else setIssue('probeFailed')
    } finally {
      setOperation(null)
    }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!provider || !/\P{White_Space}/u.test(model) || /\p{Cc}/u.test(model)) {
      setIssue('invalidModel')
      setFeedback(undefined)
      const field = event.currentTarget.elements.namedItem(provider ? 'model' : 'provider')
      if (field instanceof HTMLElement) field.focus()
      return
    }
    void change({ provider, model })
  }

  const busy = operation !== null
  const saved = view.phase === 'ready' ? view.saved : null
  const matchesSaved = saved?.provider === provider && saved.model === model
  return (
    <EditorDialog title={t.aiModel} busy={busy} onClose={onClose}>
      {view.phase === 'ready' ? (
        <>
          <p className="field-help">{t.modelScope}</p>
          <p className="model-summary">{saved
            ? <>{t.currentModel} · {modelProviders[saved.provider]} · <code>{saved.model}</code></>
            : t.modelEmpty}</p>
          <form onSubmit={submit} noValidate aria-busy={busy}
            onInput={() => { setIssue(undefined); setFeedback(undefined) }}>
            <fieldset disabled={busy}>
              <label htmlFor="model-provider">{t.provider}</label>
              <select id="model-provider" name="provider" value={provider} required
                aria-invalid={!provider && issue === 'invalidModel'}
                onChange={event => { setProvider(event.target.value as ModelProvider); setModel('') }}>
                <option value="" disabled>{t.chooseProvider}</option>
                {Object.entries(modelProviders).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
              </select>
              <label htmlFor="model-id">{t.modelId}</label>
              <input id="model-id" name="model" value={model} required spellCheck={false} autoCapitalize="none"
                aria-invalid={Boolean(provider && (issue === 'invalidModel' || issue === 'oversizedModel'))}
                onChange={event => setModel(event.target.value)} />
              {provider === 'yandex' &&
                <p className="field-help"><code>{'gpt://<folder>/<model>/latest'}</code></p>}
              {provider === 'ollama' && <p className="field-help">{t.ollamaHelp}</p>}
              <div className="editor-actions">
                {saved && <button type="button" className="channel-link"
                  onClick={() => { void change(null) }}>{t.clearModel}</button>}
                <button type="submit" className="primary" disabled={matchesSaved}>
                  {operation === 'save' ? t.saving : t.save}
                </button>
              </div>
            </fieldset>
          </form>
          {saved && <div className="model-probe">
            <p className="field-help">{matchesSaved ? t.probeHelp : t.saveBeforeProbe}</p>
            <button className="secondary" disabled={busy || !matchesSaved} onClick={testSaved}>
              {operation === 'probe' ? t.testing : t.testModel}
            </button>
          </div>}
          {issue && <p className="error" role="alert">{t[issue]}</p>}
          {feedback && <p role="status">{t[feedback]}</p>}
        </>
      ) : view.phase === 'loading' ? <p role="status">{t.loadingSettings}</p> : (
        <>
          <p className="error" role="alert">{view.phase === 'failed' ? t.loadSettingsFailed : t.uncertainSettings}</p>
          <button className="secondary" onClick={() => { setView({ phase: 'loading' }); setAttempt(n => n + 1) }}>
            {view.phase === 'failed' ? t.retry : t.checkSettings}
          </button>
        </>
      )}
      <div className="editor-actions">
        <button className="secondary" disabled={busy} onClick={onClose}>{t.close}</button>
      </div>
    </EditorDialog>
  )
}
