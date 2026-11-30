import type { Messages } from '../../copy'
import { Timestamp } from '../../components/Timestamp'
import { EvidenceReport } from '../EvidenceReport'
import type { Draft } from './api'

export function DraftText({ draft, t }: { draft: Draft; t: Messages }) {
  return (
    <article className="material-details">
      <h3>{t.draft} v{draft.version} · {t[draft.review_status]}</h3>
      <p className="draft-text" dir="auto">{draft.text}</p>
      <details>
        <summary>{t.draftInputs}</summary>
        <dl>
          <dt>{t.postLanguage}</dt><dd>{draft.language}</dd>
          <dt>{t.postStyle}</dt><dd>{draft.style}</dd>
          <dt>{t.postLimit}</dt><dd>{draft.max_characters}</dd>
          <dt>{t.aiModel}</dt><dd>{draft.provider} · {draft.model}</dd>
          <dt>{t.generatedAt}</dt><dd><Timestamp value={draft.generated_at} /></dd>
          {draft.edited_at && <><dt>{t.editedAt}</dt><dd><Timestamp value={draft.edited_at} /></dd></>}
        </dl>
        <EvidenceReport saved={draft.evidence} t={t} />
      </details>
    </article>
  )
}
