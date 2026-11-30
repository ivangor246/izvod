import { expect, test } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const collection = channel + '/materials'
const item = { id: 42, title: 'Survey', article_url: 'https://source.example/survey', event_id: null,
  classification_review_required: false, matching_event_ids: [],
  feed_urls: [], collected_at: '2026-04-01T08:00:00Z', body: null, published_at: null }

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
  await page.route(collection + '/*/assessment', route => route.fulfill({ status: 404 }))
})

test('owner compares, inspects a candidate and resolves an ambiguous event', async ({ page }) => {
  const event = '9007199254740997'
  let assigned = false
  let ambiguous = false
  let comparisons = 0
  const queueReads: string[] = []
  function row() {
    return JSON.stringify(item).replace('"event_id":null', '"event_id":' + (assigned ? event : 'null'))
      .replace('"matching_event_ids":[]', '"matching_event_ids":' + (ambiguous ? `[${event},3]` : '[]'))
      .replace('"classification_review_required":false', '"classification_review_required":' + ambiguous)
  }
  await page.route(collection + '?*', route => {
    const queue = new URL(route.request().url()).searchParams.get('queue')
    queueReads.push(queue ?? 'all')
    const body = queue === 'classification_review' && !ambiguous ? '[]' : '[' + row() + ']'
    return route.fulfill({ contentType: 'application/json', body })
  })
  await page.route(collection + '/42', route => route.fulfill({ contentType: 'application/json', body: row() }))
  await page.route(collection + '/42/classify', route => {
    expect(route.request().method()).toBe('POST')
    comparisons++
    ambiguous = true
    return route.fulfill({ status: 409, contentType: 'application/json', body: `{"matching_event_ids":[${event},3]}` })
  })
  await page.route(channel + '/events/' + event, route => route.fulfill({ json: { id: 1, material_ids: [5, 9] } }))
  await page.route(collection + '/9', route => route.fulfill({
    json: { ...item, id: 9, title: 'Earlier survey', article_url: 'https://source.example/earlier' },
  }))
  await page.route(channel + '/events/' + event + '/materials/42', route => {
    expect(route.request().method()).toBe('PUT')
    expect(route.request().postData()).toBeNull()
    assigned = true
    ambiguous = false
    return route.fulfill({ contentType: 'application/json', body: `{"event_id":${event}}` })
  })

  await page.goto('/#channels/7/materials')
  const open = page.getByRole('button', { name: 'Survey' })
  const classify = page.getByRole('button', { name: 'Find matching event' })
  await open.click()
  await expect(classify).toBeVisible()
  expect(comparisons).toBe(0)
  await classify.click()
  const candidate = page.getByText(`Event #${event}`, { exact: true })
  await expect(candidate).toBeVisible()
  await page.getByRole('button', { name: 'Close' }).click()
  await page.getByLabel('Needs event review').check()
  await open.click()
  await candidate.click()
  await expect(page.getByText('Earlier survey')).toBeVisible()
  await expect(page.getByRole('link', { name: 'https://source.example/earlier' })).toBeVisible()
  await page.getByRole('button', { name: 'Assign to this event' }).click()
  await expect(candidate).toBeVisible()
  await expect(classify).toHaveCount(0)
  await page.getByRole('button', { name: 'Close' }).click()
  await expect(page.getByText('No materials await event review.')).toBeVisible()
  expect(queueReads.at(-1)).toBe('classification_review')
  expect(comparisons).toBe(1)
})

test('legacy review entries can become separate events and a lost response is checked without another write',
  async ({ page }) => {
    const id = '9007199254740999'
    let writes = 0
    const row = () => JSON.stringify({
      ...item, event_id: writes ? 350 : null, classification_review_required: !writes,
    }).replace('"id":42', '"id":' + id)
    await page.route(collection + '?*', route => route.fulfill({
      contentType: 'application/json', body: '[' + row() + ']',
    }))
    await page.route(collection + '/' + id, route => route.fulfill({ contentType: 'application/json', body: row() }))
    await page.route(channel + '/events', route => {
      expect(route.request().method()).toBe('POST')
      expect(route.request().postData()).toBe(`{"groups":[[${id}]]}`)
      writes++
      return route.abort('timedout')
    })
    await page.goto('/#channels/7/materials')
    await page.getByRole('button', { name: 'Survey' }).click()
    await expect(page.getByText('No candidates were saved.', { exact: false })).toBeVisible()
    await page.getByRole('button', { name: 'Create separate event' }).click()
    await page.getByRole('button', { name: 'Check saved assignment' }).click()
    await expect(page.getByText('Event #350')).toBeVisible()
    expect(writes).toBe(1)
  })

test('empty conflict allows comparison again and a unique match is displayed', async ({ page }) => {
  let calls = 0
  await page.route(collection + '?*', route => route.fulfill({ json: [item] }))
  await page.route(collection + '/42', route => route.fulfill({ json: { ...item, event_id: calls === 2 ? 11 : null } }))
  await page.route(collection + '/42/classify', route => {
    calls++
    return calls === 1 ? route.fulfill({ status: 409 }) : route.fulfill({ json: { event_id: 11 } })
  })
  await page.goto('/#channels/7/materials')
  await page.getByRole('button', { name: 'Survey' }).click()
  const classify = page.getByRole('button', { name: 'Find matching event' })
  await classify.click()
  await expect(page.getByRole('alert')).toContainText('model')
  await classify.click()
  const link = page.getByRole('link', { name: 'Event #11' })
  await expect(link).toHaveAttribute('href', '#channels/7/events/11')
  await expect(classify).toHaveCount(0)
  await page.route(channel + '/events/*/evidence', route => route.fulfill({ status: 404 }))
  await page.route(channel + '/events/11', route => route.fulfill({ json: { id: 11, material_ids: [42] } }))
  await link.click()
  await expect(page.getByRole('button', { name: 'Material #42' })).toBeVisible()
  expect(calls).toBe(2)
})

test('owner inspects an older event before assigning an unclassified article', async ({ page }) => {
  const cursor = 9007199254740997n
  const older = cursor - 1n
  const pages: (string | null)[] = []
  let writes = 0
  let inspections = 0
  const comparisons: string[] = []
  page.on('request', request => {
    if (request.url().endsWith('/classify')) comparisons.push(request.url())
  })
  await page.route(collection + '?*', route => route.fulfill({ json: [item] }))
  await page.route(collection + '/42', route => route.fulfill({
    contentType: 'application/json', body: JSON.stringify(item).replace('"event_id":null',
      '"event_id":' + (writes ? older : 'null')),
  }))
  await page.route(channel + '/events?*', route => {
    const query = new URL(route.request().url()).searchParams
    expect(query.get('limit')).toBe('21')
    expect(query.has('queue')).toBe(false)
    const before = query.get('before_id')
    pages.push(before)
    const ids = before ? [older] : Array.from({ length: 21 }, (_, i) => cursor + BigInt(19 - i))
    const rows = ids.map(id => `{"id":${id},"title":"${id === older ? 'Archive' : 'Survey'}","material_count":1}`)
    return route.fulfill({ contentType: 'application/json', body: '[' + rows.join(',') + ']' })
  })
  await page.route(channel + '/events/' + older, route => {
    inspections++
    return route.fulfill({ contentType: 'application/json', body: `{"id":${older},"material_ids":[99]}` })
  })
  await page.route(collection + '/99', route => route.fulfill({ json: { ...item, id: 99, title: 'Earlier report' } }))
  await page.route(channel + '/events/' + older + '/materials/42', route => {
    expect(route.request().method()).toBe('PUT')
    writes++
    return route.fulfill({ contentType: 'application/json', body: `{"event_id":${older}}` })
  })

  await page.goto('/#channels/7/materials')
  await page.getByRole('button', { name: 'Survey' }).click()
  const dialog = page.getByRole('dialog')
  const picker = dialog.getByRole('button', { name: 'Choose an existing event' })
  await expect(picker).toBeVisible()
  expect(pages).toEqual([])
  await picker.click()
  await dialog.getByRole('button', { name: 'Next page' }).click()
  const archived = dialog.getByText('Archive #' + older, { exact: true })
  await expect(archived).toBeVisible()
  expect(pages).toEqual([null, String(cursor)])
  expect(inspections).toBe(0)
  await archived.click()
  await expect(dialog.getByText('Article for comparison')).toBeVisible()
  await expect(dialog.getByText('Earlier report')).toBeVisible()
  expect(writes).toBe(0)
  await dialog.getByRole('button', { name: 'Assign to this event' }).click()
  const saved = dialog.getByRole('link', { name: 'Event #' + older })
  await expect(saved).toHaveAttribute('href', '#channels/7/events/' + older)
  await expect(picker).toHaveCount(0)
  expect(writes).toBe(1)
  expect(comparisons).toEqual([])
})

test('direct event creation reloads an assignment saved concurrently', async ({ page }) => {
  let writes = 0
  await page.route(collection + '?*', route => route.fulfill({ json: [item] }))
  await page.route(collection + '/42', route => route.fulfill({ json: { ...item, event_id: writes ? 71 : null } }))
  await page.route(channel + '/events', route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postDataJSON()).toEqual({ groups: [[42]] })
    writes++
    return route.fulfill({ status: 409 })
  })
  await page.goto('/#channels/7/materials')
  await page.getByRole('button', { name: 'Survey' }).click()
  const create = page.getByRole('button', { name: 'Create separate event' })
  await create.click()
  await expect(page.getByRole('alert')).toContainText('Your choice was not saved')
  await expect(page.getByRole('link', { name: 'Event #71' })).toHaveAttribute('href', '#channels/7/events/71')
  await expect(create).toHaveCount(0)
  expect(writes).toBe(1)
})
