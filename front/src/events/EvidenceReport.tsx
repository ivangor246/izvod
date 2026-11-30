import { Timestamp } from '../components/Timestamp'
import type { Messages } from '../copy'
import { SourceLink } from '../materials/SourceLink'
import type { SavedEvidence } from './evidence'

export function EvidenceReport({ saved, t }: { saved: SavedEvidence; t: Messages }) {
  const { report } = saved
  return (
    <article className="material-details">
      <h3>{report.claim}</h3>
      <p>{report.reason}</p>
      <dl>
        <dt>{t.evidenceScore}</dt><dd>{report.score === null ? t.noScore : `${report.score}/100`}</dd>
        <dt>{t.coverage}</dt><dd>{report.sources.length} / {saved.total_materials}</dd>
        <dt>{t.evidencePolicy}</dt><dd>{saved.policy_accepted ? t.policyMet : t.policyUnmet}</dd>
        <dt>{t.aiModel}</dt><dd>{report.provider} · {report.model}</dd>
        <dt>{t.checkedAt}</dt><dd><Timestamp value={report.checked_at} /></dd>
      </dl>
      <h3>{t.checkedSources}</h3>
      <ul className="material-list">{report.sources.map(source => (
        <li key={source.material_id}>
          <p>{t.material} #{source.material_id} · {t.sourceRoles[source.role]}</p>
          <SourceLink url={source.article_url} />
          {source.origin_id !== null && <p>{t.reportingOrigin} #{source.origin_id}</p>}
          {source.origin_id === null && (source.role === 'primary' || source.role === 'supporting') &&
            <p>{t.originUnknown}</p>}
          {saved.authoritative_material_ids.includes(source.material_id) && <p>{t.authoritativeFeed}</p>}
        </li>
      ))}</ul>
    </article>
  )
}
