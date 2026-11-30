import { ApiError, request } from '../../api'
import { editorialJson, readEditorial } from '../../editorialApi'

export type Delivery = {
  attempt_id: string
  version: string
  chat_id: string
  bot_id: string
} & ({ state: 'sent'; message_id: string } | { state: 'not_sent' | 'unconfirmed' })

export type DeliveryAction =
  | { kind: 'publish'; version: string }
  | { kind: 'sent'; attempt: string; message: string }
  | { kind: 'not_sent'; attempt: string }

export function validPositiveId(value: string) {
  return /^[1-9]\d{0,18}$/.test(value) && BigInt(value) <= 9223372036854775807n
}

function integer(value: string) {
  if (!validPositiveId(value)) throw new Error('Expected a positive 64-bit integer')
  return value
}

export async function latestDelivery(path: string, signal: AbortSignal) {
  try {
    return await readEditorial<Delivery>(path, signal)
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) return null
    throw failure
  }
}

export async function updateDelivery(path: string, action: DeliveryAction, signal: AbortSignal) {
  const response = await request(path, {
    method: action.kind === 'publish' ? 'POST' : 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: deliveryBody(action),
    signal: AbortSignal.any([signal, AbortSignal.timeout(action.kind === 'publish' ? 60_000 : 15_000)]),
  })
  return editorialJson<Delivery>(response)
}

function deliveryBody(action: DeliveryAction) {
  switch (action.kind) {
    case 'publish':
      return `{"expected_version":${integer(action.version)}}`
    case 'sent':
      return `{"attempt_id":${integer(action.attempt)},"outcome":"sent","message_id":${integer(action.message)}}`
    case 'not_sent':
      return `{"attempt_id":${integer(action.attempt)},"outcome":"not_sent"}`
  }
}
