import { expect, test } from '@playwright/test'

const channel = '**/api/v1/channels/8'
const endpoint = channel + '/rss-sources'
const feed = { id: 12, url: 'https://source.example/atom', authoritative: false }
const path = '/#channels/8/feeds'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 8, name: 'Botany', topic: 'Plants' }],
  }))
  await page.route(channel + '/materials?*', route => route.fulfill({ json: [] }))
})

test('subscribe, preview, collect and unsubscribe within the selected channel', async ({ page }) => {
  const changes: string[] = []
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: [] })
    expect(route.request().postDataJSON()).toEqual({ url: feed.url + '#latest', authoritative: false })
    changes.push('subscribe')
    return route.fulfill({ json: feed, status: 201 })
  })
  await page.route(endpoint + '/12/authority', route => {
    expect(route.request().method()).toBe('PUT')
    expect(route.request().postDataJSON()).toEqual({ authoritative: true })
    changes.push('trust')
    return route.fulfill({ json: { ...feed, authoritative: true } })
  })
  await page.route(endpoint + '/12/entries', route => {
    if (route.request().method() === 'GET') {
      changes.push('preview')
      return route.fulfill({ json: [{
        title: 'Field notes', article_url: 'https://source.example/log', body: '<em>Observation</em>',
        published_at: '2026-11-01T12:00:00Z',
      }] })
    }
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBeNull()
    const inserted = changes.includes('collect') ? 0 : 2
    changes.push('collect')
    return route.fulfill({ json: { inserted } })
  })
  await page.route(endpoint + '/12', route => {
    expect(route.request().method()).toBe('DELETE')
    changes.push('remove')
    return route.fulfill({ status: 204 })
  })
  await page.goto('/#channels/8/materials')
  await page.getByRole('link', { name: 'RSS feeds' }).click()
  await expect(page.getByText('No feed subscriptions yet.')).toBeVisible()
  await page.getByLabel('Feed URL').fill(feed.url + '#latest')
  await page.getByRole('button', { name: 'Subscribe', exact: true }).click()
  const row = page.getByRole('listitem').filter({ hasText: feed.url })
  await row.getByRole('checkbox', { name: 'Trusted feed' }).check()
  await expect(row.getByRole('checkbox')).toBeChecked()
  await row.getByRole('button', { name: 'Preview feed' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('link')).toHaveAttribute('href', 'https://source.example/log')
  await dialog.getByText('Saved source text').click()
  await expect(dialog.getByText('<em>Observation</em>')).toBeVisible()
  await dialog.getByRole('button', { name: 'Close' }).click()
  expect(changes).toEqual(['subscribe', 'trust', 'preview'])
  for (const count of [2, 0]) {
    await row.getByRole('button', { name: 'Collect now' }).click()
    await expect(page.getByRole('status')).toContainText('New materials: ' + count)
  }
  page.once('dialog', dialog => dialog.dismiss())
  await row.getByRole('button', { name: 'Unsubscribe' }).click()
  await expect(row).toBeVisible()
  page.once('dialog', dialog => dialog.accept())
  await row.getByRole('button', { name: 'Unsubscribe' }).click()
  await expect(page.getByText('No feed subscriptions yet.')).toBeVisible()
  expect(changes).toEqual(['subscribe', 'trust', 'preview', 'collect', 'collect', 'remove'])
})

test('a lost subscription response can be read back, and an expired session returns to sign-in', async ({ page }) => {
  let added = false
  let writes = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: added ? [feed] : [] })
    added = true
    writes++
    return route.abort('timedout')
  })
  await page.route(endpoint + '/12/entries', route => route.fulfill({ status: 401 }))
  await page.goto(path)
  await page.getByLabel('Feed URL').fill(feed.url)
  await page.getByRole('button', { name: 'Subscribe', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('Could not confirm the change')
  await page.getByRole('button', { name: 'Reload subscriptions' }).click()
  await expect(page.getByRole('listitem')).toContainText(feed.url)
  expect(writes).toBe(1)
  await page.getByRole('button', { name: 'Preview feed' }).click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})

test('RSS schedule accepts whole minutes and an empty interval restores manual collection', async ({ page }) => {
  let minutes: number | null = null
  const writes: (number | null)[] = []
  await page.route(endpoint, route => route.fulfill({ json: [] }))
  await page.route(channel + '/collection-schedule', route => {
    if (route.request().method() === 'PUT') {
      const body = route.request().postDataJSON()
      expect(body).toEqual({ interval_minutes: writes.length ? null : 60 })
      minutes = body.interval_minutes
      writes.push(minutes)
    }
    return route.fulfill({ json: { interval_minutes: minutes } })
  })
  await page.goto(path)
  const open = page.getByRole('button', { name: 'RSS collection schedule' })
  const dialog = page.getByRole('dialog')
  const input = dialog.getByRole('spinbutton')
  const save = dialog.getByRole('button', { name: 'Save', exact: true })
  await open.click()
  await expect(input).toHaveValue('')
  for (const invalid of ['0', '1.5', '4294967296']) {
    await input.fill(invalid)
    await save.click()
    await expect(input).toBeFocused()
  }
  expect(writes).toEqual([])
  await input.fill('60')
  await save.click()
  await expect(dialog).toHaveCount(0)
  await open.click()
  await expect(input).toHaveValue('60')
  await input.fill('')
  await save.click()
  await expect(dialog).toHaveCount(0)
  expect(writes).toEqual([60, null])
})
