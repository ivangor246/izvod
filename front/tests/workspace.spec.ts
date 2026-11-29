import { expect, test } from '@playwright/test'

test('owner signs in, reloads the channel list and signs out', async ({ page }) => {
  let signedIn = false
  let attempts = 0
  await page.route('**/api/v1/channels', route => signedIn
    ? route.fulfill({ json: [{ id: 42, name: 'Observatory', topic: 'Astronomy' }] })
    : route.fulfill({ status: 401 }))
  await page.route('**/api/v1/auth/session', async route => {
    if (route.request().method() === 'DELETE') signedIn = false
    else {
      expect(route.request().method()).toBe('POST')
      expect(route.request().postDataJSON()).toEqual({ password: 'fixture password' })
      attempts++
      if (attempts <= 2) return route.fulfill({ status: attempts === 1 ? 401 : 429 })
      signedIn = true
    }
    return route.fulfill({ status: 204 })
  })

  await page.goto('/')
  const password = page.getByLabel('Owner password')
  await password.fill('fixture password')
  await page.getByRole('button', { name: 'Show password' }).click()
  await expect(password).toHaveAttribute('type', 'text')
  const submit = page.getByRole('button', { name: 'Sign in', exact: true })
  await submit.click()
  await expect(page.getByRole('alert')).toHaveText('Incorrect owner password.')
  await submit.click()
  await expect(page.getByRole('alert')).toContainText('Too many attempts')
  await submit.click()
  await expect(page.getByRole('rowheader')).toHaveText('Observatory')
  await page.reload()
  await expect(page.getByRole('cell', { name: 'Astronomy' })).toBeVisible()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(password).toBeVisible()
  await expect(page.getByText('Observatory')).toHaveCount(0)
})

test('owner retries a failed list and keeps display preferences on mobile', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 })
  await page.emulateMedia({ colorScheme: 'dark' })
  let available = false
  await page.route('**/api/v1/channels', route => available
    ? route.fulfill({ json: [] })
    : route.fulfill({ status: 503 }))
  await page.goto('/')
  await expect(page.getByRole('heading')).toHaveText('Could not reach the workspace.')
  await page.getByLabel('Language').selectOption('ru')
  await page.getByLabel('Оформление').selectOption('light')
  available = true
  await page.getByRole('button', { name: 'Повторить' }).click()
  await expect(page.getByRole('heading', { name: 'Каналов пока нет' })).toBeVisible()
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('lang', 'ru')
  await expect(page.locator('html')).toHaveCSS('color-scheme', 'light')
  await page.getByLabel('Оформление').selectOption('system')
  await expect(page.locator('html')).toHaveCSS('color-scheme', 'dark')
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
})
