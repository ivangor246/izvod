import type { Messages } from '../copy'
import { Timestamp } from '../components/Timestamp'
import { SourceLink } from './SourceLink'
import type { MaterialDetails } from './api'

export function MaterialArticle({ item, t }: { item: MaterialDetails; t: Messages }) {
  return (
    <>
      {item.title && <h3>{item.title}</h3>}
      <dl>
        <dt>{t.sourceUrl}</dt><dd><SourceLink url={item.article_url} /></dd>
        <dt>{t.collectedAt}</dt><dd><Timestamp value={item.collected_at} /></dd>
        {item.published_at && <><dt>{t.publishedAt}</dt><dd><Timestamp value={item.published_at} /></dd></>}
        {item.feed_urls.length > 0 && <>
          <dt>{t.sourceFeeds}</dt><dd><ul>{item.feed_urls.map(url =>
            <li key={url}><SourceLink url={url} /></li>)}</ul></dd>
        </>}
      </dl>
      {item.body ? <details><summary>{t.sourceBody}</summary><pre>{item.body}</pre></details> :
        <p className="field-help">{t.noBody}</p>}
    </>
  )
}
