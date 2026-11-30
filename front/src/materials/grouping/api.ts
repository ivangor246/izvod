import { request } from '../../api'
import { editorialJson, positiveInteger } from '../../editorialApi'

export const maxGroupMaterials = 8

function idList(ids: string[]) {
  return `[${ids.map(positiveInteger).join(',')}]`
}

export async function previewGroups(channel: number, ids: string[], signal: AbortSignal) {
  const response = await request(`channels/${channel}/events/preview`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: `{"material_ids":${idList(ids)}}`,
    signal: AbortSignal.any([signal, AbortSignal.timeout(70_000)]),
  })
  const { groups } = await editorialJson<{ groups: (number | string)[][] }>(response)
  const partition = groups.map(group => group.map(String))
  const members = partition.flat()
  if (partition.some(group => !group.length) || members.length !== ids.length ||
      new Set(members).size !== ids.length || members.some(id => !ids.includes(id))) {
    throw new Error('Invalid event grouping')
  }
  return partition
}

export function saveGroups(channel: number, groups: string[][], signal: AbortSignal) {
  return request(`channels/${channel}/events`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: `{"groups":[${groups.map(idList).join(',')}]}`,
    signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
  })
}
