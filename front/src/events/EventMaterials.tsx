import { useCallback, useState } from 'react'
import type { Messages } from '../copy'
import { materialDetails, pageSize } from '../materials/api'
import { MaterialArticle } from '../materials/MaterialArticle'
import { MaterialRead } from '../materials/MaterialRead'

interface Props {
  channel: number
  ids: string[]
  t: Messages
  onExpired: () => void
}

export function EventMaterials({ channel, ids, t, onExpired }: Props) {
  const [offset, setOffset] = useState(0)
  const [opened, setOpened] = useState<string>()

  function turnPage(offset: number) {
    setOpened(undefined)
    setOffset(offset)
  }

  return (
    <section>
      <h2>{t.materials} · {ids.length}</h2>
      <ul className="material-list">{ids.slice(offset, offset + pageSize).map(id => (
        <li key={id}>
          <button className="channel-link" aria-expanded={opened === id}
            onClick={() => setOpened(opened === id ? undefined : id)}>{t.material} #{id}</button>
          {opened === id && <SourceArticle channel={channel} id={id} t={t} onExpired={onExpired} />}
        </li>
      ))}</ul>
      {offset > 0 && <button className="secondary"
        onClick={() => turnPage(offset - pageSize)}>{t.previousPage}</button>}
      {offset + pageSize < ids.length && <button className="secondary"
        onClick={() => turnPage(offset + pageSize)}>{t.nextPage}</button>}
    </section>
  )
}

function SourceArticle({ channel, id, t, onExpired }: Omit<Props, 'ids'> & { id: string }) {
  const load = useCallback((signal: AbortSignal) => materialDetails(channel, id, signal), [channel, id])
  return (
    <MaterialRead t={t} load={load} onExpired={onExpired}>{item =>
      <article className="material-details"><MaterialArticle item={item} t={t} /></article>
    }</MaterialRead>
  )
}
