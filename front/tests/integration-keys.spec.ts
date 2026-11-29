import { expect, test } from '@playwright/test'

const endpoint = '**/api/v1/integrations/*/credential'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [] }))
})

test('owner manages deployment keys before creating any channels', async ({ page }) => {
  const keys = new Map<string, string>()
  const writes: string[] = []
  await page.route(endpoint, route => {
    const req = route.request()
    const id = new URL(req.url()).pathname.split('/')[4]
    if (req.method() === 'GET') return route.fulfill({ json: { configured: keys.has(id) } })
    writes.push(id)
    if (req.method() === 'PUT') keys.set(id, req.postDataJSON().api_key)
    else if (req.method() === 'DELETE') keys.delete(id)
    return route.fulfill({ status: 204 })
  })
  await page.goto('/')
  const open = page.getByRole('button', { name: 'Integration keys' })
  await open.click()
  const dialog = page.getByRole('dialog')
  const provider = dialog.getByRole('combobox', { name: 'Integration', exact: true })
  const field = dialog.getByLabel('Bot token')
  const save = dialog.getByRole('button', { name: 'Save', exact: true })
  await expect(field).toHaveAttribute('type', 'password')
  await field.fill('space inside')
  await save.click()
  await expect(field).toHaveAttribute('aria-invalid', 'true')
  expect(writes).toHaveLength(0)
  await field.fill('fixture-token')
  await save.click()
  await expect(dialog.getByRole('status')).toHaveText('Key saved.')
  await expect(field).toHaveValue('')
  expect(keys.get('telegram')).toBe('fixture-token')
  await field.fill('replacement-token')
  await dialog.getByRole('button', { name: 'Replace key' }).click()
  await expect(field).toBeEnabled()
  expect(keys.get('telegram')).toBe('replacement-token')

  for (const id of ['brave-search', 'openai', 'anthropic', 'deepseek', 'yandex']) {
    await provider.selectOption(id)
    await expect(dialog.getByRole('status')).toHaveText('No key is stored.')
    await dialog.getByLabel('API key').fill(`fixture-${id}`)
    await save.click()
    await expect(dialog.getByRole('status')).toHaveText('Key saved.')
    expect(keys.get(id)).toBe(`fixture-${id}`)
  }
  await provider.selectOption('telegram')
  await expect(dialog.getByRole('status')).toHaveText('A key is stored.')
  await expect(field).toHaveValue('')
  const remove = dialog.getByRole('button', { name: 'Remove key' })
  await remove.click()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  expect(keys.get('telegram')).toBe('replacement-token')
  await remove.click()
  await remove.click()
  await expect(dialog.getByRole('status')).toHaveText('Key removed.')
  expect(keys.size).toBe(5)
  await dialog.getByRole('button', { name: 'Close' }).click()
  await expect(open).toBeFocused()
})

test('owner can retry storage setup and check a replacement after losing the response', async ({ page }) => {
  let available = false
  let writes = 0
  await page.route(endpoint, route => {
    if (!available) return route.fulfill({ status: 503 })
    if (route.request().method() === 'GET') return route.fulfill({ json: { configured: true } })
    writes++
    return writes === 1 ? route.abort('timedout') : route.fulfill({ status: 401 })
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'Integration keys' }).click()
  await expect(page.getByRole('alert')).toContainText('IZVOD_MASTER_KEY')
  available = true
  await page.getByRole('button', { name: 'Try again' }).click()
  const field = page.getByLabel('Bot token')
  await field.fill('fixture-new')
  const replace = page.getByRole('button', { name: 'Replace key' })
  await replace.click()
  await page.getByRole('button', { name: 'Check key status' }).click()
  await expect(page.getByText('The replacement is unconfirmed.', { exact: false })).toBeVisible()
  await expect(field).toHaveValue('')
  expect(writes).toBe(1)
  await field.fill('fixture-new')
  await replace.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})

test('switching providers and closing the dialog discard an unsubmitted key', async ({ page }) => {
  await page.route(endpoint, route => {
    expect(route.request().method()).toBe('GET')
    return route.fulfill({ json: { configured: false } })
  })
  await page.goto('/')
  const open = page.getByRole('button', { name: 'Integration keys' })
  await open.click()
  const provider = page.getByRole('combobox', { name: 'Integration', exact: true })
  await page.getByLabel('Bot token').fill('unsaved-bot-key')
  await provider.selectOption('openai')
  const key = page.getByLabel('API key')
  await expect(key).toHaveValue('')
  await key.fill('unsaved-provider-key')
  await page.keyboard.press('Escape')
  await open.click()
  await expect(key).toHaveValue('')
})
