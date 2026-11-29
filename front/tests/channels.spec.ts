import { expect, test } from '@playwright/test'
import type { Channel } from '../src/api'

test('owner creates, edits and cancels changes to a channel', async ({ page }) => {
  let saved: Channel | undefined
  let writes = 0
  const initialTopic = '🚀'.repeat(2000)
  await page.route('**/api/v1/channels', async route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: saved ? [saved] : [] })
    expect(route.request().method()).toBe('POST')
    expect(route.request().postDataJSON()).toEqual({ name: 'Observatory', topic: initialTopic })
    writes++
    saved = { id: 7, name: 'Observatory', topic: initialTopic }
    return route.fulfill({ status: 201, json: saved })
  })
  await page.route('**/api/v1/channels/7', async route => {
    expect(route.request().method()).toBe('PUT')
    const settings = { name: 'Space desk', topic: 'Launches' }
    expect(route.request().postDataJSON()).toEqual(settings)
    writes++
    saved = { id: 7, ...settings }
    return route.fulfill({ json: saved })
  })

  await page.goto('/')
  const create = page.getByRole('button', { name: 'Create channel' })
  await create.click()
  const dialog = page.getByRole('dialog')
  const name = dialog.getByLabel('Channel name')
  const topic = dialog.getByLabel('Topic')
  const save = dialog.getByRole('button', { name: 'Save' })
  await topic.fill('Astronomy')
  await save.click()
  await expect(name).toHaveAttribute('aria-invalid', 'true')
  await name.fill('\u0085 Observatory  ')
  await topic.fill('🚀'.repeat(2001))
  await save.click()
  await expect(topic).toHaveAttribute('aria-invalid', 'true')
  expect(writes).toBe(0)
  await topic.fill(initialTopic)
  await save.click()
  await expect(page.getByRole('rowheader')).toHaveText('Observatory')
  await expect(create).toBeFocused()

  const edit = page.getByRole('button', { name: 'Edit channel: Observatory' })
  await edit.click()
  await expect(name).toHaveValue('Observatory')
  await expect(topic).toHaveValue(initialTopic)
  await name.fill('Discard me')
  await page.keyboard.press('Escape')
  await expect(edit).toBeFocused()
  expect(writes).toBe(1)
  await edit.click()
  await expect(name).toHaveValue('Observatory')
  await name.fill('Space desk')
  await topic.fill('Launches')
  await save.click()
  await expect(page.getByRole('rowheader')).toHaveText('Space desk')
  await page.reload()
  await expect(page.getByRole('cell', { name: 'Launches' })).toBeVisible()
  expect(writes).toBe(2)
})

test('a rejected write keeps the input and an expired session returns to sign-in', async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 8, name: 'Art', topic: 'Exhibitions' }],
  }))
  let status = 422
  await page.route('**/api/v1/channels/8', route => route.fulfill({ status }))
  await page.goto('/')
  await page.getByRole('button', { name: 'Edit channel: Art' }).click()
  await page.getByLabel('Topic').fill('Museums')
  const save = page.getByRole('button', { name: 'Save' })
  await save.click()
  await expect(page.getByRole('alert')).toContainText('server rejected')
  await expect(page.getByLabel('Topic')).toHaveValue('Museums')
  status = 503
  await save.click()
  await expect(page.getByRole('alert')).toContainText('Could not confirm')
  await expect(page.getByLabel('Topic')).toHaveValue('Museums')
  await page.getByRole('button', { name: 'Check channel list' }).click()
  await page.getByRole('button', { name: 'Edit channel: Art' }).click()
  status = 401
  await save.click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('owner recovers the saved channel after a lost create response', async ({ page }) => {
  let writes = 0
  await page.route('**/api/v1/channels', route => {
    if (route.request().method() === 'POST') {
      writes++
      return route.abort('timedout')
    }
    const rows = writes ? [{ id: 1, name: 'Nature', topic: 'Botany' }] : []
    return route.fulfill({ json: rows })
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'Create channel' }).click()
  await page.getByLabel('Channel name').fill('Nature')
  await page.getByLabel('Topic').fill('Botany')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('alert')).toContainText('Could not confirm')
  await page.getByRole('button', { name: 'Check channel list' }).click()
  await expect(page.getByRole('rowheader')).toHaveText('Nature')
  expect(writes).toBe(1)
})
