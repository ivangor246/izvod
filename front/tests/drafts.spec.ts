import { expect, test, type Page } from '@playwright/test'

const event = '**/api/v1/channels/7/events/12'
const endpoint = event + '/draft'
const url = 'https://source.example/log'
const footer = '\n\n' + url

function draft(version: number, body = 'First paragraph.\n\nSecond paragraph.', status = 'pending') {
  return {
    version, text: body + footer, review_status: status, language: 'English', style: 'Concise', max_characters: 180,
    evidence: {
      report: { claim: 'A recorded observation', reason: 'Field notes', score: 71, sources: [
        { material_id: 1, origin_id: 1, role: 'primary', article_url: url },
      ], provider: 'ollama', model: 'fixture', checked_at: '2026-03-11T00:00:00Z' },
      policy_accepted: false, total_materials: 2, authoritative_material_ids: [],
    },
    provider: 'ollama', model: 'fixture', generated_at: '2026-03-12T00:00:00Z', edited_at: null,
  }
}

async function open(page: Page) {
  await page.goto('/#channels/7/events/12')
  await page.getByRole('button', { name: 'Open draft' }).click()
  return page.getByRole('dialog')
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
  await page.route(event, route => route.fulfill({ json: { id: 12, material_ids: [1, 2] } }))
  await page.route(event + '/evidence', route => route.fulfill({ status: 404 }))
})

test('generate, edit, review and inspect the previous draft without changing it', async ({ page }) => {
  const writes: string[] = []
  let saved: ReturnType<typeof draft> | undefined
  const body = 'Observation 🌱\n\nNew line.'
  await page.route(endpoint, route => {
    const method = route.request().method()
    if (method === 'GET') return saved ? route.fulfill({ json: saved }) : route.fulfill({ status: 404 })
    writes.push(method)
    if (method === 'POST') {
      expect(route.request().postDataJSON()).toEqual({ expected_version: 0 })
      saved = draft(1)
    } else {
      expect(route.request().postDataJSON()).toEqual({ expected_version: 1, text: body + footer })
      saved = draft(2, body)
    }
    return route.fulfill({ status: 201, json: saved })
  })
  await page.route(endpoint + '/review', route => {
    const { status, expected_version } = route.request().postDataJSON()
    expect(route.request().method()).toBe('PUT')
    expect(expected_version).toBe(2)
    writes.push(status)
    saved = draft(2, body, status)
    return route.fulfill({ status: 204 })
  })
  await page.route(endpoint + '?version=1', route => route.fulfill({ json: draft(1) }))

  const dialog = await open(page)
  await expect(dialog.getByText('No draft has been saved for this event.')).toBeVisible()
  expect(writes).toEqual([])
  await dialog.getByRole('button', { name: 'Generate draft', exact: true }).click()
  await expect(dialog.getByRole('heading', { name: 'Draft v1 · Awaiting review' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Edit draft' }).click()
  const field = dialog.getByRole('textbox')
  await expect(field).toHaveValue('First paragraph.\n\nSecond paragraph.')
  await field.fill('🌱'.repeat(181))
  await expect(dialog.getByRole('button', { name: 'Save', exact: true })).toBeDisabled()
  await field.fill(body)
  await expect(dialog.getByText('Characters including source links', { exact: false }))
    .toContainText(String([...(body + footer)].length) + ' / 180')
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  const decisions = [['Approve', 'Approved'], ['Reopen review', 'Awaiting review'], ['Reject', 'Rejected']]
  for (const [label, status] of decisions) {
    await dialog.getByRole('button', { name: label, exact: true }).click()
    await expect(dialog.getByRole('heading', { name: 'Draft v2 · ' + status })).toBeVisible()
  }
  await dialog.getByRole('button', { name: 'Previous revision' }).click()
  await expect(dialog.getByRole('heading', { name: 'Draft v1 · Awaiting review' })).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Approve' })).toHaveCount(0)
  await dialog.getByText('Format and evidence used for this revision').click()
  await expect(dialog.getByRole('link', { name: url })).toHaveAttribute('href', url)
  await dialog.getByRole('button', { name: 'Load latest draft' }).click()
  await expect(dialog.getByRole('heading', { name: 'Draft v2 · Rejected' })).toBeVisible()
  expect(writes).toEqual(['POST', 'PUT', 'approved', 'pending', 'rejected'])
})

test('a conflicting edit survives reloading and cannot overwrite the newer revision', async ({ page }) => {
  let current = 1
  let writes = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: draft(current, 'Server version ' + current) })
    expect(route.request().postDataJSON()).toEqual({ expected_version: 1, text: 'My edit' + footer })
    current = 2
    writes++
    return route.fulfill({ status: 409 })
  })
  const dialog = await open(page)
  await dialog.getByRole('button', { name: 'Edit draft' }).click()
  await dialog.getByRole('textbox').fill('My edit')
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  await dialog.getByRole('button', { name: 'Load latest draft' }).click()
  await expect(dialog.getByRole('heading', { name: 'Draft v2 · Awaiting review' })).toBeVisible()
  await expect(dialog.getByRole('textbox')).toHaveValue('My edit')
  await expect(dialog.getByRole('textbox')).not.toBeEditable()
  await expect(dialog.getByRole('button', { name: 'Save', exact: true })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await dialog.getByRole('button', { name: 'Edit draft' }).click()
  await expect(dialog.getByRole('textbox')).toHaveValue('Server version 2')
  expect(writes).toBe(1)
})

test('an uncertain review can be read back with the exact version beyond JS integer precision', async ({ page }) => {
  const version = '9007199254740993'
  let reviewed = false
  let writes = 0
  await page.route(endpoint, route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify(draft(1, 'Observed', reviewed ? 'approved' : 'pending'))
      .replace('"version":1', '"version":' + version),
  }))
  await page.route(endpoint + '/review', route => {
    expect(route.request().postData()).toBe(`{"expected_version":${version},"status":"approved"}`)
    reviewed = true
    writes++
    return route.abort('timedout')
  })
  const dialog = await open(page)
  await dialog.getByRole('button', { name: 'Approve', exact: true }).click()
  await expect(dialog.getByRole('alert')).toContainText('Could not confirm the change')
  await dialog.getByRole('button', { name: 'Load latest draft' }).click()
  await expect(dialog.getByRole('heading', { name: 'Draft v' + version + ' · Approved' })).toBeVisible()
  expect(writes).toBe(1)
})

test('regeneration uses the displayed version and preserves the draft on provider failure', async ({ page }) => {
  let attempts = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: draft(2, 'Approved text', 'approved') })
    expect(route.request().method()).toBe('POST')
    expect(route.request().postDataJSON()).toEqual({ expected_version: 2 })
    attempts++
    return attempts === 1 ? route.fulfill({ status: 502 }) : route.fulfill({ status: 201, json: draft(3) })
  })
  await page.route(endpoint + '/review', route => route.fulfill({ status: 401 }))
  const dialog = await open(page)
  const generate = dialog.getByRole('button', { name: 'Generate new revision' })
  await generate.click()
  await expect(dialog.getByRole('alert')).toContainText('could not generate a valid draft')
  await expect(dialog.getByRole('heading', { name: 'Draft v2 · Approved' })).toBeVisible()
  await generate.click()
  await expect(dialog.getByRole('heading', { name: 'Draft v3 · Awaiting review' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Approve', exact: true }).click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})
