import { expect, test } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const event = '9007199254740997'
const source = '9007199254740999'
const contentType = 'application/json'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
})

test('filtered events keep the cursor when returning from a source inspection', async ({ page }) => {
  await page.route(channel + '/events/*/evidence', route => route.fulfill({ status: 404 }))
  const cursors: (string | null)[] = []
  let articleReads = 0
  await page.route(channel + '/events?*', route => {
    const query = new URL(route.request().url()).searchParams
    expect(query.get('limit')).toBe('21')
    if (!query.has('queue')) return route.fulfill({ json: [] })
    if (query.get('queue') === 'unconfirmed') return route.fulfill({ json: [{
      id: 4, title: 'Send in progress', material_count: 1, draft: { version: 2, review_status: 'approved' },
      delivery: { version: 1, state: 'unconfirmed' },
    }] })
    expect(query.get('queue')).toBe('review')
    const before = query.get('before_id')
    cursors.push(before)
    const row = { title: 'Notes', material_count: 2, draft: { version: 3, review_status: 'pending' }, delivery: null }
    const ids = before ? [BigInt(event) - 1n] : Array.from({ length: 21 }, (_, i) => BigInt(event) + BigInt(19 - i))
    const body = JSON.stringify(ids.map(id => ({ ...row, id: String(id), title: 'Notes ' + id })))
      .replace(/"id":"(\d+)"/g, '"id":$1')
    return route.fulfill({ contentType, body })
  })
  const older = String(BigInt(event) - 1n)
  await page.route(channel + '/events/' + older, route => route.fulfill({
    contentType, body: `{"id":${older},"material_ids":[1,${source}]}`,
  }))
  await page.route(channel + '/materials/*', route => {
    articleReads++
    expect(route.request().url()).toContain('/materials/' + source)
    return route.fulfill({ json: {
      title: 'Survey', article_url: 'https://source.example/survey', body: 'Field notes',
      collected_at: '2026-04-01T08:00:00Z', published_at: null, feed_urls: [],
    } })
  })

  await page.goto('/')
  await page.getByRole('link', { name: 'Events: Botany' }).click()
  await expect(page.getByText('No events yet.')).toBeVisible()
  const filter = page.getByLabel('Show events')
  await filter.selectOption('review')
  await page.getByRole('button', { name: 'Next page' }).click()
  await expect(page.getByText('Draft v3 · Awaiting review')).toBeVisible()
  await page.getByRole('link', { name: 'Notes ' + older }).click()
  await expect(page.getByRole('heading', { name: 'Event #' + older })).toBeVisible()
  const member = page.getByRole('button', { name: 'Material #' + source })
  await expect(member).toBeVisible()
  expect(articleReads).toBe(0)
  await member.click()
  await expect(page.getByRole('link', { name: 'https://source.example/survey' })).toBeVisible()
  expect(articleReads).toBe(1)
  await page.goBack()
  await expect(filter).toHaveValue('review')
  await expect(page.getByRole('link', { name: 'Notes ' + older })).toBeVisible()
  expect(cursors.at(-1)).toBe(event)
  await filter.selectOption('unconfirmed')
  await expect(page.getByText('Telegram v1 · Unconfirmed')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Previous page' })).toHaveCount(0)
})

test('a direct event link reports a missing event and handles an expired session on retry', async ({ page }) => {
  let reads = 0
  await page.route(channel + '/events/' + event, route => route.fulfill({ status: ++reads === 1 ? 404 : 401 }))
  await page.goto('/#channels/7/events/' + event)
  await expect(page.getByRole('alert')).toHaveText('This channel or event is no longer available.')
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})
