import { expect, test } from '@playwright/test'

test('owner follows an imported source to a saved and approved first draft', async ({ page }) => {
  const channel = '**/api/v1/channels/7'
  const materials = channel + '/materials'
  const events = channel + '/events'
  const article = 'https://observatory.example/first-light#report'
  const claim = 'The telescope recorded first light.'
  const material = { id: 42, article_url: article, title: null, classification_review_required: false,
    matching_event_ids: [], event_id: null as number | null }
  const event = { id: 19, material_ids: [material.id] }
  const path = events + '/' + event.id
  const model = { provider: 'ollama', model: 'fixture' }
  const date = '2026-04-01T10:00:00Z'
  const evidence = {
    report: { ...model, checked_at: date, claim, reason: 'A firsthand observation.', score: null,
      sources: [{ material_id: material.id, origin_id: material.id, role: 'primary', article_url: article }] },
    total_materials: 1, policy_accepted: true, authoritative_material_ids: [],
  }
  const draft = { ...model, version: 1, review_status: 'pending', text: claim + '\n\n' + article,
    language: 'English', style: 'Concise', max_characters: 500, evidence, generated_at: date, edited_at: null }
  let imported = false
  let checked = false
  let generated = false
  const writes: string[] = []
  page.on('request', request => {
    if (request.method() !== 'GET') writes.push(request.method() + ' ' + new URL(request.url()).pathname)
  })
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 7, name: 'Observatory', topic: 'Astronomy' }],
  }))
  await page.route(materials + '?*', route => route.fulfill({ json: imported ? [material] : [] }))
  await page.route(materials, route => {
    expect(route.request().postDataJSON()).toEqual({ article_url: article })
    imported = true
    return route.fulfill({ status: 201, json: { id: material.id } })
  })
  await page.route(materials + '/42', route => route.fulfill({
    json: { ...material, feed_urls: [], published_at: null, collected_at: date, body: claim },
  }))
  await page.route(materials + '/42/assessment', route => route.fulfill({ status: 404 }))
  await page.route(events, route => {
    expect(route.request().postDataJSON()).toEqual({ groups: [[material.id]] })
    material.event_id = event.id
    return route.fulfill({ status: 201, json: [event] })
  })
  await page.route(path, route => route.fulfill({ json: event }))
  await page.route(path + '/evidence', route => {
    if (route.request().method() === 'POST') checked = true
    return checked ? route.fulfill({ json: evidence }) : route.fulfill({ status: 404 })
  })
  await page.route(path + '/draft', route => {
    if (route.request().method() === 'GET') {
      return generated ? route.fulfill({ json: draft }) : route.fulfill({ status: 404 })
    }
    expect(checked).toBe(true)
    expect(route.request().postDataJSON()).toEqual({ expected_version: 0 })
    generated = true
    return route.fulfill({ status: 201, json: draft })
  })
  await page.route(path + '/draft/review', route => {
    expect(route.request().postDataJSON()).toEqual({ expected_version: draft.version, status: 'approved' })
    draft.review_status = 'approved'
    return route.fulfill({ status: 204 })
  })

  await page.goto('/')
  await page.getByRole('link', { name: 'Materials: Observatory' }).click()
  await page.getByLabel('Article URL').fill(article)
  await page.getByRole('button', { name: 'Import article' }).click()
  await page.getByRole('button', { name: 'View material' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('button', { name: 'Create separate event' }).click()
  await dialog.getByRole('link', { name: 'Event #19' }).click()
  await page.getByRole('button', { name: 'Check evidence', exact: true }).click()
  await expect(page.getByRole('heading', { name: claim })).toBeVisible()
  await expect(page.getByRole('link', { name: article })).toHaveAttribute('href', article)
  const openDraft = page.getByRole('button', { name: 'Open draft' })
  await openDraft.click()
  await dialog.getByRole('button', { name: 'Generate draft' }).click()
  await expect(dialog.getByText(draft.text, { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: 'Approve', exact: true }).click()
  const approved = dialog.getByRole('heading', { name: 'Draft v1 · Approved' })
  await expect(approved).toBeVisible()
  await page.reload()
  await openDraft.click()
  await expect(approved).toBeVisible()
  await expect(dialog.getByText(draft.text, { exact: true })).toBeVisible()
  expect(writes).toEqual([
    'POST /api/v1/channels/7/materials', 'POST /api/v1/channels/7/events',
    'POST /api/v1/channels/7/events/19/evidence', 'POST /api/v1/channels/7/events/19/draft',
    'PUT /api/v1/channels/7/events/19/draft/review',
  ])
})
