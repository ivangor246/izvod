import { ApiError, request, type TelegramDestination } from '../../api'
import { editorialJson, positiveInteger, readEditorial } from '../../editorialApi'

export type Delivery = {
  attempt_id: string
  version: string
  chat_id: string
  bot_id: string
} & ({ state: 'sent'; message_id: string } | { state: 'queued' | 'not_sent' | 'unconfirmed' })

export type DeliveryAction =
  | { kind: 'publish'; version: string; destination: TelegramDestination }
  | { kind: 'sent'; attempt: string; message: string }
  | { kind: 'not_sent'; attempt: string }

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
      return `{"expected_version":${positiveInteger(action.version)},`
        + `"expected_chat_id":${action.destination.chat_id},"expected_bot_id":${action.destination.bot_id}}`
    case 'sent': {
      const message = positiveInteger(action.message)
      return `{"attempt_id":${positiveInteger(action.attempt)},"outcome":"sent","message_id":${message}}`
    }
    case 'not_sent':
      return `{"attempt_id":${positiveInteger(action.attempt)},"outcome":"not_sent"}`
  }
}
