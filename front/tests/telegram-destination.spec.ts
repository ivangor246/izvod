import { expect, test } from '@playwright/test'
import type { TelegramDestination } from '../src/api'

const endpoint = '**/api/v1/channels/8/telegram-destination'
const verified = {
  chat_id: -1001234567890, bot_id: 7654321, title: 'Bookshelf', verified_at: '2026-04-01T10:25:00Z',
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 7, name: 'Nature', topic: 'Plants' }, { id: 8, name: 'Books', topic: 'Reading' }],
  }))
})

test('owner links a public channel, rechecks by ID, replaces it and unlinks', async ({ page }) => {
  let destination: TelegramDestination | null = null
  const writes: (number | string)[] = []
  await page.route(endpoint, route => {
    const request = route.request()
    if (request.method() === 'DELETE') {
      destination = null
      return route.fulfill({ status: 204 })
    }
    if (request.method() === 'PUT') {
      const { chat_id } = request.postDataJSON()
      writes.push(chat_id)
      destination = { ...verified, chat_id: typeof chat_id === 'number' ? chat_id : verified.chat_id }
    }
    return route.fulfill({ json: { destination } })
  })

  await page.goto('/')
  const open = page.getByRole('button', { name: 'Telegram: Books' })
  const field = page.getByLabel('Telegram username or channel ID')
  const link = page.getByRole('button', { name: 'Verify and link' })
  await open.click()
  await expect(page.getByText('No Telegram channel linked.')).toBeVisible()
  for (const invalid of ['books', '-9007199254740993', '1234']) {
    await field.fill(invalid)
    await link.click()
    await expect(field).toHaveAttribute('aria-invalid', 'true')
  }
  expect(writes).toHaveLength(0)
  await field.fill(' @books ')
  await link.click()
  await expect(page.getByRole('status')).toContainText('Telegram destination updated')
  await expect(open).toBeFocused()
  await open.click()
  await expect(field).toHaveValue(String(verified.chat_id))
  await expect(page.getByText(verified.title)).toBeVisible()
  await expect(page.getByText(String(verified.bot_id))).toBeVisible()
  await expect(page.locator('time')).toHaveAttribute('datetime', verified.verified_at)
  await page.getByRole('button', { name: 'Verify again' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await open.click()
  await field.fill('-1009876543210')
  await link.click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(writes).toEqual(['@books', verified.chat_id, -1009876543210])
  await open.click()
  await expect(field).toHaveValue('-1009876543210')
  await page.getByRole('button', { name: 'Unlink channel' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await open.click()
  await expect(page.getByText('No Telegram channel linked.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Unlink channel' })).toHaveCount(0)
})

test('owner can correct setup errors and reload after a concurrent change or lost response', async ({ page }) => {
  let status = 503
  let destination: TelegramDestination | null = verified
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: { destination } })
    if (route.request().method() === 'DELETE') {
      destination = null
      return route.abort('timedout')
    }
    return route.fulfill({ status })
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'Telegram: Books' }).click()
  const field = page.getByLabel('Telegram username or channel ID')
  await field.fill('@other')
  const link = page.getByRole('button', { name: 'Verify and link' })
  const error = page.getByRole('alert')
  await link.click()
  await expect(error).toContainText('configure the Telegram bot token')
  status = 422
  await link.click()
  await expect(error).toContainText('permission to post')
  await expect(field).toHaveValue('@other')
  status = 502
  await link.click()
  await expect(error).toContainText('verification is unavailable')
  status = 409
  destination = { ...verified, title: 'New destination' }
  await link.click()
  await expect(error).toContainText('changed during this request')
  const reload = page.getByRole('button', { name: 'Check saved settings' })
  await reload.click()
  await expect(page.getByText('New destination')).toBeVisible()
  await page.getByRole('button', { name: 'Unlink channel' }).click()
  await expect(error).toContainText('Could not confirm')
  await reload.click()
  await expect(page.getByText('No Telegram channel linked.')).toBeVisible()
  status = 401
  await field.fill('@other')
  await link.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})
