import { expect, test } from '@playwright/test'

const list = '**/api/v1/channels/7/materials?*'
const collection = '**/api/v1/channels/7/materials'
const article = 'https://source.example/article#observations'
const channels = [{ id: 7, name: 'Botany', topic: 'Plants' }, { id: 9, name: 'Music', topic: 'Recordings' }]

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: channels }))
})

test('owner imports an article, reads its source and can reopen a duplicate', async ({ page }) => {
  const summary = { id: 42, title: null, article_url: article }
  let writes = 0
  await page.route(list, route => route.fulfill({ json: writes ? [summary] : [] }))
  await page.route(collection, route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postDataJSON()).toEqual({ article_url: article })
    return route.fulfill({ status: ++writes === 1 ? 201 : 200, json: { id: 42 } })
  })
  await page.route('**/api/v1/channels/7/materials/42', route => route.fulfill({
    json: { ...summary, feed_urls: [], published_at: null, collected_at: '2026-04-01T10:00:00Z',
      body: '<h1>Field notes</h1>' },
  }))
  await page.route('**/api/v1/channels/7/materials/42/assessment', route => route.fulfill({ status: 404 }))

  await page.goto('/')
  await page.getByRole('link', { name: 'Materials: Botany' }).click()
  await expect(page.getByText('No materials collected yet.')).toBeVisible()
  const field = page.getByLabel('Article URL')
  const submit = page.getByRole('button', { name: 'Import article' })
  await field.fill('https://user:password@source.example/article')
  await submit.click()
  await expect(field).toHaveAttribute('aria-invalid', 'true')
  expect(writes).toBe(0)
  await field.fill(article)
  await submit.click()
  await expect(page.getByText('Article imported.', { exact: false })).toBeVisible()
  await page.getByRole('button', { name: article, exact: true }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('link', { name: article })).toHaveAttribute('href', article)
  await dialog.getByText('Saved source text').click()
  await expect(dialog.locator('pre')).toHaveText('<h1>Field notes</h1>')
  await expect(dialog.getByRole('heading', { name: 'Field notes' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await field.fill(article)
  await submit.click()
  await expect(page.getByText('This article was already collected.', { exact: false })).toBeVisible()
  await page.getByRole('button', { name: 'View material' }).click()
  await expect(dialog.getByRole('link', { name: article })).toBeVisible()
  await dialog.getByRole('button', { name: 'Close' }).click()
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Materials · Botany' })).toBeVisible()
  await page.getByRole('link', { name: 'Channels', exact: true }).click()
  await expect(page.getByRole('link', { name: 'Materials: Music' })).toBeVisible()
  expect(writes).toBe(2)
})

test('material pages use the exact cursor and do not skip the lookahead record', async ({ page }) => {
  const ids = Array.from({ length: 21 }, (_, i) => 9007199254741050n - BigInt(i))
  const queries: string[] = []
  const queues: (string | null)[] = []
  await page.route(list, route => {
    const params = new URL(route.request().url()).searchParams
    expect(params.get('limit')).toBe('21')
    const cursor = params.get('before_id')
    queries.push(cursor ?? 'first')
    queues.push(params.get('queue'))
    const items = cursor ? ids.filter(id => id < BigInt(cursor)) : ids
    const body = items.map(id => `{"id":${id},"title":"Article ${id}","article_url":"https://example.org/${id}"}`)
    return route.fulfill({ contentType: 'application/json', body: '[' + body.join(',') + ']' })
  })
  await page.goto('/#channels/7/materials')
  const next = page.getByRole('button', { name: 'Next page' })
  await next.click()
  await expect(page.getByRole('button', { name: `Article ${ids[20]}` })).toBeVisible()
  await expect(next).toHaveCount(0)
  await page.getByRole('button', { name: 'Previous page' }).click()
  await expect(next).toBeVisible()
  await next.click()
  await expect(next).toHaveCount(0)
  await page.getByLabel('Needs event review').check()
  await next.click()
  await expect(page.getByRole('button', { name: `Article ${ids[20]}` })).toBeVisible()
  const cursor = ids[19].toString()
  expect(queries).toEqual(['first', cursor, 'first', cursor, 'first', cursor])
  expect(queues).toEqual([null, null, null, null, 'classification_review', 'classification_review'])
})

test('owner retries a failed read, keeps a rejected URL and signs in again on session expiry', async ({ page }) => {
  let available = false
  let status = 502
  await page.route(list, route => available ? route.fulfill({ json: [] }) : route.fulfill({ status: 503 }))
  await page.route(collection, route => route.fulfill({ status }))
  await page.goto('/#channels/7/materials')
  await expect(page.getByRole('alert')).toContainText('Could not load')
  available = true
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByText('No materials collected yet.')).toBeVisible()
  const field = page.getByLabel('Article URL')
  await field.fill(article)
  const submit = page.getByRole('button', { name: 'Import article' })
  await submit.click()
  await expect(page.getByRole('alert')).toContainText('could not download')
  await expect(field).toHaveValue(article)
  status = 401
  await submit.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})
