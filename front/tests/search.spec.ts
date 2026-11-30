import { expect, test } from '@playwright/test'

const channel = '**/api/v1/channels/8'
const endpoint = channel + '/web-search'
const path = '/#channels/8/search'
const first = 'https://source.example/field'
const second = 'https://source.example/garden'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 8, name: 'Botany', topic: 'Urban plants' }],
  }))
  await page.route(channel + '/materials?*', route => route.fulfill({ json: [] }))
})

test('preview is explicit and fresh collection reports duplicates and failed articles', async ({ page }) => {
  const calls: string[] = []
  await page.route(endpoint, route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBeNull()
    calls.push('preview')
    return route.fulfill({ json: [
      { article_url: first, title: 'Field notes', description: '<b>Flowering season</b>' },
      { article_url: second, title: 'Garden', description: null },
    ] })
  })
  await page.route(endpoint + '/collect', route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBeNull()
    calls.push('collect')
    return route.fulfill({ json: { inserted: 2, skipped: 1, failed_urls: [second] } })
  })

  await page.goto('/#channels/8/materials')
  await page.getByRole('link', { name: 'Web search' }).click()
  await expect(page.getByRole('heading', { name: 'Web search · Botany' })).toBeVisible()
  await expect(page.getByText('Urban plants', { exact: true })).toBeVisible()
  expect(calls).toEqual([])
  await page.getByRole('button', { name: 'Preview results' }).click()
  const results = page.getByRole('listitem')
  await expect(results).toHaveCount(2)
  await expect(results.first().getByRole('link')).toHaveAttribute('href', first)
  await expect(results.first()).toContainText('<b>Flowering season</b>')
  await expect(results.last().getByRole('link')).toHaveAttribute('href', second)
  expect(calls).toEqual(['preview'])
  await page.getByRole('button', { name: 'Search and collect' }).click()
  await expect(page.getByRole('status')).toContainText('New materials: 2 · Duplicates skipped: 1')
  await expect(page.getByRole('heading', { name: 'Articles that could not be collected' })).toBeVisible()
  await expect(results.getByRole('link')).toHaveAttribute('href', second)
  await page.getByRole('link', { name: 'Materials · Botany' }).click()
  await expect(page.getByRole('heading', { name: 'Materials · Botany' })).toBeVisible()
  expect(calls).toEqual(['preview', 'collect'])
})

test('empty results, missing credentials, uncertain collection and expired sessions', async ({ page }) => {
  let status = 503
  let collections = 0
  await page.route(endpoint, route => status === 200 ? route.fulfill({ json: [] }) : route.fulfill({ status }))
  await page.route(endpoint + '/collect', route => {
    collections++
    return route.abort('timedout')
  })
  await page.goto(path)
  const preview = page.getByRole('button', { name: 'Preview results' })
  await preview.click()
  await expect(page.getByRole('alert')).toContainText('Brave Search key')
  status = 502
  await preview.click()
  await expect(page.getByRole('alert')).toContainText('could not complete the request')
  status = 200
  await preview.click()
  await expect(page.getByRole('status')).toHaveText('No results for this topic.')
  await page.getByRole('button', { name: 'Search and collect' }).click()
  await expect(page.getByRole('alert')).toContainText('Check Materials')
  status = 401
  await preview.click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
  expect(collections).toBe(1)
})

test('web search interval is independent of RSS and can be returned to manual collection', async ({ page }) => {
  const writes: (number | null)[] = []
  let interval: number | null = 120
  await page.route(channel + '/**', route => {
    expect(new URL(route.request().url()).pathname).toBe('/api/v1/channels/8/web-search/schedule')
    if (route.request().method() === 'PUT') {
      const body = route.request().postDataJSON()
      expect(body).toEqual({ interval_minutes: writes.length ? null : 60 })
      interval = body.interval_minutes
      writes.push(interval)
    }
    return route.fulfill({ json: { interval_minutes: interval } })
  })
  await page.goto(path)
  const open = page.getByRole('button', { name: 'Web search schedule' })
  const dialog = page.getByRole('dialog')
  const input = dialog.getByRole('spinbutton')
  await open.click()
  await expect(input).toHaveValue('120')
  await input.fill('60')
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await open.click()
  await expect(input).toHaveValue('60')
  await input.fill('')
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('status')).toHaveText('Web search schedule saved.')
  expect(writes).toEqual([60, null])
})
