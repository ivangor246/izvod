import { expect, test } from '@playwright/test'
import type { SavedAssessment } from '../src/materials/api'

const collection = '**/api/v1/channels/7/materials'
const endpoint = collection + '/42/assessment'
const settings = '**/api/v1/channels/7/assessment-settings'
const material = { id: 42, title: 'Plant life', article_url: 'https://source.example/plants' }
const snapshot: SavedAssessment = {
  topic: 'Urban flora', provider: 'ollama', model: 'local-model', assessed_at: '2026-04-01T09:15:00Z',
  result: { relevance: 'high', timeliness: 'unknown', interest: 'medium', reason: 'A local botanical survey.' },
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 7, name: 'Botany', topic: 'Plants' }, { id: 8, name: 'Books', topic: 'Reading' }],
  }))
  await page.route(collection + '?*', route => route.fulfill({ json: [material] }))
  await page.route(collection + '/42', route => route.fulfill({
    json: { ...material, feed_urls: [], published_at: null, collected_at: '2026-04-01T08:00:00Z', body: null },
  }))
  await page.goto('/#channels/7/materials')
})

test('owner assesses explicitly and can read the same saved result after reopening', async ({ page }) => {
  let saved: SavedAssessment | null = null
  let requests = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') {
      return saved ? route.fulfill({ json: saved }) : route.fulfill({ status: 404 })
    }
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBeNull()
    requests++
    saved = snapshot
    return route.fulfill({ json: saved.result })
  })
  const open = page.getByRole('button', { name: 'Plant life' })
  await open.click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText('No saved assessment yet.')).toBeVisible()
  expect(requests).toBe(0)
  await dialog.getByRole('button', { name: 'Assess material' }).click()
  for (const text of ['High', 'Unknown', 'Medium', 'Urban flora', 'ollama · local-model', snapshot.result.reason]) {
    await expect(dialog.getByText(text, { exact: true })).toBeVisible()
  }
  await expect(dialog.locator('time').last()).toHaveAttribute('datetime', snapshot.assessed_at)
  await dialog.getByRole('button', { name: 'Close' }).click()
  await open.click()
  await expect(dialog.getByRole('button', { name: 'Assess again' })).toBeVisible()
  expect(requests).toBe(1)
})

test('failed refresh keeps the stored result and recovery reads without another model call', async ({ page }) => {
  let code = 409
  let writes = 0
  let saved = snapshot
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: saved })
    writes++
    if (code === 0) {
      saved = { ...snapshot, result: { ...snapshot.result, reason: 'Revised assessment.' } }
      return route.abort('timedout')
    }
    return route.fulfill({ status: code })
  })
  await page.getByRole('button', { name: material.title }).click()
  const reassess = page.getByRole('button', { name: 'Assess again' })
  const error = page.getByRole('alert')
  await reassess.click()
  await expect(error).toContainText('no selected model')
  code = 503
  await reassess.click()
  await expect(error).toContainText('provider key')
  code = 502
  await reassess.click()
  await expect(error).toContainText('usable assessment')
  await expect(page.getByText(snapshot.result.reason)).toBeVisible()
  code = 0
  await reassess.click()
  await expect(error).toContainText('Could not confirm')
  await page.getByRole('button', { name: 'Read saved assessment' }).click()
  await expect(page.getByText('Revised assessment.')).toBeVisible()
  expect(writes).toBe(4)
  code = 401
  await reassess.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})

test('automatic assessment is set for the selected channel and can be turned off', async ({ page }) => {
  let enabled = false
  const writes: boolean[] = []
  await page.route(settings, route => {
    if (route.request().method() === 'PUT') {
      const body = route.request().postDataJSON()
      expect(body).toEqual({ enabled: !enabled })
      enabled = body.enabled
      writes.push(enabled)
    }
    return route.fulfill({ json: { enabled } })
  })
  const open = page.getByRole('button', { name: 'Automatic assessment' })
  await open.click()
  const toggle = page.getByRole('checkbox', { name: 'Assess materials automatically' })
  await expect(toggle).not.toBeChecked()
  await toggle.check()
  await page.getByRole('button', { name: 'Cancel' }).click()
  expect(writes).toEqual([])
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await open.click()
  await toggle.check()
  await save.click()
  await expect(page.getByText('Automatic assessment settings saved.')).toBeVisible()
  await open.click()
  await expect(toggle).toBeChecked()
  await toggle.uncheck()
  await save.click()
  await expect(open).toBeFocused()
  expect(writes).toEqual([true, false])
})
