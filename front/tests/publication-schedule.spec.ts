import { expect, test } from '@playwright/test'
import type { PublicationSchedule } from '../src/api'

const endpoint = '**/api/v1/channels/12/publication-schedule'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({
    json: [{ id: 8, name: 'Books', topic: 'Reviews' }, { id: 12, name: 'Garden', topic: 'Plants' }],
  }))
})

test('owner edits a weekly schedule and disables it by removing all times', async ({ page }) => {
  let schedule: PublicationSchedule = { time_zone: 'UTC', slots: [{ weekday: 7, time: '23:59' }] }
  const writes: PublicationSchedule[] = []
  await page.route(endpoint, route => {
    if (route.request().method() === 'PUT') {
      schedule = route.request().postDataJSON()
      writes.push(schedule)
    }
    return route.fulfill({ json: schedule })
  })
  await page.goto('/')
  const open = page.getByRole('button', { name: 'Schedule: Garden' })
  await open.click()
  const dialog = page.getByRole('dialog', { name: 'Schedule · Garden' })
  const zone = dialog.getByLabel('Time zone')
  const days = dialog.getByLabel('Day of the week')
  const times = dialog.getByLabel('Time', { exact: true })
  const save = dialog.getByRole('button', { name: 'Save', exact: true })
  await expect(days.first()).toHaveValue('7')
  await expect(times.first()).toHaveValue('23:59')
  await zone.fill(' Europe/Moscow ')
  await dialog.getByRole('button', { name: 'Add time' }).click()
  await save.click()
  await expect(times.last()).toBeFocused()
  await days.last().selectOption('7')
  await times.last().fill('23:59')
  await save.click()
  await expect(dialog.getByRole('alert')).toContainText('already appear')
  expect(writes).toHaveLength(0)
  await days.last().selectOption('1')
  await times.last().fill('00:00')
  await save.click()
  await expect(page.getByRole('status')).toContainText('Publication schedule saved')
  expect(writes).toEqual([{
    time_zone: 'Europe/Moscow', slots: [{ weekday: 7, time: '23:59' }, { weekday: 1, time: '00:00' }],
  }])
  await expect(open).toBeFocused()
  await open.click()
  await expect(zone).toHaveValue('Europe/Moscow')
  await dialog.getByRole('button', { name: /Remove time · Sunday/ }).click()
  await dialog.getByRole('button', { name: /Remove time · Monday/ }).click()
  await expect(dialog.getByText('With no times set, scheduled delivery is off.')).toBeVisible()
  await save.click()
  await expect(dialog).toHaveCount(0)
  expect(writes[1]).toEqual({ time_zone: 'Europe/Moscow', slots: [] })
})

test('owner corrects a rejected time zone and checks the result of an unconfirmed save', async ({ page }) => {
  let schedule: PublicationSchedule = { time_zone: 'UTC', slots: [] }
  let writes = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') return route.fulfill({ json: schedule })
    writes++
    if (writes === 1) return route.fulfill({ status: 422, body: 'Unknown time zone' })
    schedule = route.request().postDataJSON()
    return route.abort('timedout')
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'Schedule: Garden' }).click()
  const zone = page.getByLabel('Time zone')
  await zone.fill('Unknown')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await save.click()
  await expect(page.getByRole('alert')).toContainText('Check the time zone')
  await expect(zone).toHaveValue('Unknown')
  await zone.fill('Asia/Tokyo')
  await save.click()
  await page.getByRole('button', { name: 'Check saved settings' }).click()
  await expect(zone).toHaveValue('Asia/Tokyo')
  await zone.fill('GMT')
  await page.keyboard.press('Escape')
  expect(writes).toBe(2)
  expect(schedule.time_zone).toBe('Asia/Tokyo')
})
