import { expect, test } from '@playwright/test'

const initial = { language: 'English', style: 'News brief', max_characters: 750, auto_publish: false }
const endpoint = '**/api/v1/channels/32/publication-settings'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 5, name: 'Books', topic: 'Reviews' }, { id: 32, name: 'Science', topic: 'Research' }],
  }))
})

test('owner configures post format and changes the publishing mode only when selected', async ({ page }) => {
  let settings = { ...initial }
  const updates: object[] = []
  await page.route(endpoint, route => {
    if (route.request().method() === 'PUT') {
      const update = route.request().postDataJSON()
      updates.push(update)
      settings = { ...settings, ...update }
    }
    return route.fulfill({ json: settings })
  })
  await page.goto('/')
  const open = page.getByRole('button', { name: /Publication settings: Science/ })
  const dialog = page.getByRole('dialog', { name: /Science/ })
  await open.click()
  const language = dialog.getByLabel('Post language')
  const style = dialog.getByLabel('Writing style')
  const limit = dialog.getByLabel('Maximum characters per post')
  const automatic = dialog.getByLabel('Allow automatic publication')
  const save = dialog.getByRole('button', { name: 'Save' })
  await expect(language).toHaveValue('English')
  await expect(automatic).not.toBeChecked()
  await language.fill('🐈'.repeat(81))
  await save.click()
  await expect(language).toBeFocused()
  await expect(language).toHaveAttribute('aria-invalid', 'true')
  await language.fill('  Français ')
  await style.fill(' ')
  await save.click()
  await expect(style).toBeFocused()
  await style.fill(' Concise ')
  await limit.fill('4097')
  await save.click()
  await expect(limit).toBeFocused()
  expect(updates).toHaveLength(0)

  settings.auto_publish = true
  await limit.fill('4096')
  await save.click()
  const format = { language: 'Français', style: 'Concise', max_characters: 4096 }
  await expect(page.getByRole('status')).toContainText('Publication settings saved')
  expect(updates).toEqual([format])
  await expect(open).toBeFocused()
  await open.click()
  await expect(automatic).toBeChecked()
  await expect(style).toHaveValue(format.style)
  await automatic.uncheck()
  await save.click()
  await expect(dialog).toHaveCount(0)
  expect(updates[1]).toEqual({ ...format, auto_publish: false })
  await open.click()
  await automatic.check()
  await save.click()
  await expect(dialog).toHaveCount(0)
  expect(updates[2]).toEqual({ ...format, auto_publish: true })
})

test('owner checks an uncertain save and returns to sign-in if the session expires', async ({ page }) => {
  let reads = 0
  let writes = 0
  let settings = { ...initial }
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') {
      reads++
      return reads === 1 ? route.fulfill({ status: 503 }) : route.fulfill({ json: settings })
    }
    writes++
    if (writes === 1) return route.fulfill({ status: 422 })
    if (writes === 2) {
      settings = { ...settings, ...route.request().postDataJSON() }
      return route.abort('timedout')
    }
    return route.fulfill({ status: 401 })
  })
  await page.goto('/')
  await page.getByRole('button', { name: /Publication settings: Science/ }).click()
  await page.getByRole('button', { name: 'Try again' }).click()
  const style = page.getByLabel('Writing style')
  const save = page.getByRole('button', { name: 'Save' })
  await style.fill('Long read')
  await save.click()
  await expect(page.getByRole('alert')).toContainText('server rejected')
  await expect(style).toHaveValue('Long read')
  await save.click()
  await page.getByRole('button', { name: 'Check saved settings' }).click()
  await expect(style).toHaveValue('Long read')
  expect(reads).toBe(3)
  expect(writes).toBe(2)
  await save.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})
