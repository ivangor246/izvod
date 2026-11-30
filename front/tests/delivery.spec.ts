import { expect, test, type Page } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const event = channel + '/events/12'
const endpoint = event + '/delivery'
const version = '9007199254740993'
const attempt = '9007199254740997'
const message = '9223372036854775807'
const chat = '-100234'
const contentType = 'application/json'

function receipt(state: 'sent' | 'not_sent' | 'unconfirmed' | 'queued') {
  const fields = `"version":${version},"attempt_id":${attempt},"chat_id":${chat},"bot_id":41,"state":"${state}"`
  return state === 'sent' ? `{${fields},"message_id":${message}}` : `{${fields}}`
}

function draft(status: string) {
  return `{"version":${version},"review_status":"${status}","text":"Field report.\\n\\nhttps://source.example/log"}`
}

async function open(page: Page) {
  await page.goto('/#channels/7/events/12')
  await page.getByRole('button', { name: 'Telegram delivery' }).click()
  return page.getByRole('dialog')
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
  await page.route(event, route => route.fulfill({ json: { id: 12, material_ids: [1] } }))
  await page.route(event + '/evidence', route => route.fulfill({ status: 404 }))
  await page.route(channel + '/telegram-destination', route => route.fulfill({
    json: { destination: { title: 'Field notes', chat_id: -100234, bot_id: 41, verified_at: '2026-11-29T12:00:00Z' } },
  }))
})

test('publishing requires the displayed approved revision and reads back a lost receipt', async ({ page }) => {
  let posts = 0
  let status = 'pending'
  await page.route(event + '/draft', route => route.fulfill({ contentType, body: draft(status) }))
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') {
      return posts ? route.fulfill({ contentType, body: receipt('sent') }) : route.fulfill({ status: 404 })
    }
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBe(
      `{"expected_version":${version},"expected_chat_id":${chat},"expected_bot_id":41}`,
    )
    posts++
    return route.abort('timedout')
  })
  const dialog = await open(page)
  const publish = dialog.getByRole('button', { name: 'Publish to Telegram v' + version })
  const refresh = dialog.getByRole('button', { name: 'Refresh delivery status' })
  await expect(dialog.getByText('Approve the latest draft before publishing.')).toBeVisible()
  await expect(publish).toHaveCount(0)
  status = 'approved'
  await refresh.click()
  await expect(dialog.getByText('Field report.', { exact: false })).toBeVisible()
  await expect(dialog.getByText('Linked channel · Field notes (-100234)')).toBeVisible()
  expect(posts).toBe(0)
  await publish.click()
  await expect(dialog.getByRole('alert')).toContainText('Could not confirm the result')
  await expect(publish).toHaveCount(0)
  await refresh.click()
  await expect(dialog.getByRole('heading', { name: 'Sent · v' + version })).toBeVisible()
  await expect(dialog.getByText(message)).toBeVisible()
  await expect(publish).toHaveCount(0)
  expect(posts).toBe(1)
})

test('reconcile the recorded revision and chat with an exact Telegram message ID', async ({ page }) => {
  let updates = 0
  await page.route(event + '/draft?version=' + version, route => route.fulfill({
    contentType, body: draft('approved'),
  }))
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ contentType, body: receipt('unconfirmed') })
    expect(route.request().method()).toBe('PUT')
    expect(route.request().postData()).toBe(`{"attempt_id":${attempt},"outcome":"sent","message_id":${message}}`)
    updates++
    return route.fulfill({ contentType, body: receipt('sent') })
  })
  const dialog = await open(page)
  await expect(dialog.getByText(chat)).toBeVisible()
  await dialog.getByText('Text from this attempt · v' + version).click()
  await expect(dialog.getByText('Field report.', { exact: false })).toBeVisible()
  await dialog.getByRole('combobox').selectOption('sent')
  const input = dialog.getByLabel('Message ID')
  const record = dialog.getByRole('button', { name: 'Record outcome' })
  for (const value of ['0', '-1', '1e2', '9223372036854775808']) {
    await input.fill(value)
    await expect(record).toBeDisabled()
  }
  await input.fill(message)
  await record.click()
  await expect(dialog.getByRole('heading', { name: 'Sent · v' + version })).toBeVisible()
  await expect(dialog.getByText(message)).toBeVisible()
  expect(updates).toBe(1)
})

test('a busy attempt stays unresolved until inspection, then permits a separate publish action', async ({ page }) => {
  let updates = 0
  let posts = 0
  await page.route(event + '/draft', route => route.fulfill({ contentType, body: draft('approved') }))
  await page.route(endpoint, route => {
    const method = route.request().method()
    if (method === 'GET') return route.fulfill({ contentType, body: receipt('unconfirmed') })
    if (method === 'POST') {
      posts++
      return route.fulfill({ contentType, body: receipt('sent') })
    }
    expect(method).toBe('PUT')
    expect(route.request().postData()).toBe(`{"attempt_id":${attempt},"outcome":"not_sent"}`)
    return ++updates === 1 ? route.fulfill({ status: 409 }) : route.fulfill({ contentType, body: receipt('not_sent') })
  })
  const dialog = await open(page)
  const record = dialog.getByRole('button', { name: 'Record outcome' })
  const publish = dialog.getByRole('button', { name: 'Publish to Telegram v' + version })
  await expect(record).toBeDisabled()
  await dialog.getByRole('combobox').selectOption('not_sent')
  await record.click()
  await expect(dialog.getByRole('alert')).toContainText('still be sending or already resolved')
  await dialog.getByRole('button', { name: 'Refresh delivery status' }).click()
  await expect(publish).toHaveCount(0)
  await dialog.getByRole('combobox').selectOption('not_sent')
  await record.click()
  await expect(dialog.getByRole('heading', { name: 'Not sent · v' + version })).toBeVisible()
  await expect(publish).toBeVisible()
  expect(posts).toBe(0)
  await publish.click()
  await expect(dialog.getByRole('heading', { name: 'Sent · v' + version })).toBeVisible()
  expect(posts).toBe(1)
})

test('missing destination prevents publishing and an expired session returns to sign-in', async ({ page }) => {
  let reads = 0
  await page.route(channel + '/telegram-destination', route => route.fulfill({ json: { destination: null } }))
  await page.route(event + '/draft', route => route.fulfill({ contentType, body: draft('approved') }))
  await page.route(endpoint, route => {
    expect(route.request().method()).toBe('GET')
    return route.fulfill({ status: ++reads === 1 ? 404 : 401 })
  })
  const dialog = await open(page)
  await expect(dialog.getByText('No Telegram channel linked.')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Publish to Telegram', exact: false })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Refresh delivery status' }).click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})

test('a queued publication waits for dispatch before the owner can reconcile it', async ({ page }) => {
  let started = false
  await page.route(endpoint, route => {
    expect(route.request().method()).toBe('GET')
    return route.fulfill({ contentType, body: receipt(started ? 'unconfirmed' : 'queued') })
  })
  const dialog = await open(page)
  await expect(dialog.getByRole('heading', { name: 'Queued · v' + version })).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Publish to Telegram', exact: false })).toHaveCount(0)
  await expect(dialog.getByRole('button', { name: 'Record outcome' })).toHaveCount(0)
  started = true
  await dialog.getByRole('button', { name: 'Refresh delivery status' }).click()
  await expect(dialog.getByRole('button', { name: 'Record outcome' })).toBeVisible()
})
