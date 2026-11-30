import { useState } from 'react'
import { evidencePolicy, saveEvidencePolicy, type EvidencePolicy } from '../api'
import { SettingsDialog, type SaveSettings, type SettingsEditorProps } from './SettingsDialog'

export function EvidencePolicyEditor(props: SettingsEditorProps) {
  return (
    <SettingsDialog {...props} title={props.t.evidencePolicy} load={evidencePolicy}
      rejection={props.t.rejectedSettings}>
      {(policy, save, saving) => <PolicyForm {...props} policy={policy} save={save} saving={saving} />}
    </SettingsDialog>
  )
}

type FormProps = SettingsEditorProps & { policy: EvidencePolicy; save: SaveSettings; saving: boolean }

function PolicyForm({ channel, policy, t, save, saving, onClose }: FormProps) {
  const [mode, setMode] = useState(policy.mode)
  return (
    <form onSubmit={event => {
      event.preventDefault()
      const percent = new FormData(event.currentTarget).get('percent')
      const updated = mode === 'minimum_score' ? { mode, percent: Number(percent) } : { mode }
      void save(() => saveEvidencePolicy(channel.id, updated))
    }}>
      <fieldset disabled={saving}>
        <label className="integration-picker">{t.evidenceRule}
          <select value={mode} onChange={e => setMode(e.target.value as EvidencePolicy['mode'])}>
            {Object.entries(t.policyModes).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
          </select>
        </label>
        {mode === 'minimum_score' && <label>{t.minimumScore}
          <input name="percent" type="number" required min="0" max="100" step="1"
            defaultValue={policy.mode === 'minimum_score' ? policy.percent : ''} />
        </label>}
        <p className="field-help">{t.policyHelp}</p>
        <div className="editor-actions">
          <button type="button" className="secondary" onClick={onClose}>{t.cancel}</button>
          <button type="submit" className="primary">{saving ? t.saving : t.save}</button>
        </div>
      </fieldset>
    </form>
  )
}
