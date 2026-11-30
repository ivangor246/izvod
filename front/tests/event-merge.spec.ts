import { expect, test, type Page } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const collection = channel + '/events'
const source = '9007199254741099'
const target = '9007199254741079'
const endpoint = collection + '/' + target + '/merged-events/' + source
const contentType = 'application/json'

function membership(merged = false) {
  return merged ? `{"id":${source},"material_ids":[],"merged_into":${target}}` : `{"id":${source},"material_ids":[9]}`
}

async function choose(page: Page) {
  await page.goto('/#channels/7/events/' + source)
  await page.getByRole('button', { name: 'Merge duplicate event', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('button', { name: 'Duplicate #' + source })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Next page' }).click()
  await dialog.getByRole('button', { name: 'Original report #' + target }).click()
  await expect(dialog.getByText('Duplicate event #' + source)).toBeVisible()
  await expect(dialog.getByText('Original report #' + target)).toBeVisible()
  return dialog
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
  await page.route(collection + '/' + source + '/evidence', route => route.fulfill({ status: 404 }))
  await page.route(collection + '?*', route => {
    const query = new URL(route.request().url()).searchParams
    expect(query.has('queue')).toBe(false)
    const before = query.get('before_id')
    if (before) expect(before).toBe(String(BigInt(target) + 1n))
    const ids = before ? [BigInt(target)] : Array.from({ length: 21 }, (_, i) => BigInt(source) - BigInt(i))
    const rows = ids.map(id => `{"id":${id},"title":"${String(id) === target ? 'Original report' : 'Duplicate'}",
      "material_count":1,"draft":null,"delivery":null}`)
    return route.fulfill({ contentType, body: '[' + rows.join(',') + ']' })
  })
})

test('merging requires confirmation and keeps the original draft revisions read-only', async ({ page }) => {
  let writes = 0
  await page.route(collection + '/' + source, route => route.fulfill({ contentType, body: membership(writes > 0) }))
  await page.route(endpoint, route => {
    expect(route.request().method()).toBe('PUT')
    expect(route.request().postData()).toBeNull()
    writes++
    return route.fulfill({ contentType, body: `{"event_id":${target}}` })
  })
  await page.route(collection + '/' + source + '/draft*', route => {
    expect(route.request().method()).toBe('GET')
    const version = new URL(route.request().url()).searchParams.has('version') ? 1 : 2
    const date = '2026-04-01T10:00:00Z'
    return route.fulfill({ json: { version, review_status: 'approved', text: 'Revision ' + version, language: 'en',
      style: 'Concise', max_characters: 200, generated_at: date, provider: 'ollama', model: 'report', edited_at: null,
      evidence: { report: { claim: '', reason: '', score: null, sources: [], checked_at: date },
        policy_accepted: true, total_materials: 1, authoritative_material_ids: [] } } })
  })
  const dialog = await choose(page)
  expect(writes).toBe(0)
  await dialog.getByRole('button', { name: 'Confirm merge' }).click()
  const survivor = page.getByRole('link', { name: 'Event #' + target })
  await expect(survivor).toHaveAttribute('href', '#channels/7/events/' + target)
  await page.reload()
  await expect(survivor).toBeVisible()
  await expect(page.getByRole('button', { name: 'Telegram delivery' })).toHaveCount(0)
  await page.getByRole('button', { name: 'View draft history' }).click()
  await expect(dialog.getByText('Revision 2', { exact: true })).toBeVisible()
  await expect(dialog.getByRole('button', { name: /generate|edit|approve|reject/i })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Previous revision' }).click()
  await expect(dialog.getByText('Revision 1', { exact: true })).toBeVisible()
  expect(writes).toBe(1)
})

test('an uncertain merge reads the source before allowing a retry of the same pair', async ({ page }) => {
  let reads = 0
  let writes = 0
  await page.route(collection + '/' + source, route => {
    reads++
    return route.fulfill({ contentType, body: membership(writes === 2) })
  })
  await page.route(endpoint, route => { writes++; return route.abort('timedout') })
  const dialog = await choose(page)
  const confirm = dialog.getByRole('button', { name: 'Confirm merge' })
  const check = dialog.getByRole('button', { name: 'Check saved merge' })
  await confirm.click()
  await expect(confirm).toHaveCount(0)
  await check.click()
  await expect(dialog.getByRole('status')).toContainText('still separate')
  await expect(dialog.getByRole('button', { name: 'Choose another event' })).toHaveCount(0)
  expect(writes).toBe(1)
  await confirm.click()
  await check.click()
  await expect(page.getByRole('link', { name: 'Event #' + target })).toBeVisible()
  expect(writes).toBe(2)
  expect(reads).toBe(3)
})

test('a protected event reports a conflict and an expired session returns to sign-in', async ({ page }) => {
  let reads = 0
  await page.route(collection + '/' + source, route => ++reads === 1
    ? route.fulfill({ contentType, body: membership() }) : route.fulfill({ status: 401 }))
  await page.route(endpoint, route => route.fulfill({ status: 409 }))
  const dialog = await choose(page)
  await dialog.getByRole('button', { name: 'Confirm merge' }).click()
  await expect(dialog.getByRole('alert')).toContainText('delivery prevents merging')
  await dialog.getByRole('button', { name: 'Check saved merge' }).click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})
