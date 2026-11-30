import { expect, test } from '@playwright/test'

const api = '**/api/v1/channels'
const channel = api + '/8'
const tasks = [
  { path: 'materials', task: 'classification', title: 'Automatic grouping',
    label: 'Group assessed materials into events' },
  { path: 'events', task: 'preparation', title: 'Automatic draft preparation',
    label: 'Prepare first drafts automatically' },
]

test.beforeEach(async ({ page }) => {
  await page.route(api, route => route.fulfill({ json: [
    { id: 7, name: 'Books', topic: 'Reading' }, { id: 8, name: 'Botany', topic: 'Plants' },
  ] }))
  await page.route(channel + '/materials?*', route => route.fulfill({ json: [] }))
  await page.route(channel + '/events?*', route => route.fulfill({ json: [] }))
})

for (const { path, task, title, label } of tasks) {
  test(`${task} changes only the selected channel task and can be disabled`, async ({ page }) => {
    const calls: string[] = []
    let enabled = false
    await page.route(api + '/*/*-settings', route => {
      expect(new URL(route.request().url()).pathname).toBe(`/api/v1/channels/8/${task}-settings`)
      const method = route.request().method()
      calls.push(method)
      if (method === 'PUT') {
        const body = route.request().postDataJSON()
        expect(body).toEqual({ enabled: !enabled })
        enabled = body.enabled
      }
      return route.fulfill({ json: { enabled } })
    })

    await page.goto('/#channels/8/' + path)
    const open = page.getByRole('button', { name: title, exact: true })
    await expect(open).toBeVisible()
    expect(calls).toEqual([])
    const dialog = page.getByRole('dialog', { name: title + ' · Botany' })
    const toggle = dialog.getByRole('checkbox', { name: label })
    await open.click()
    await expect(toggle).not.toBeChecked()
    await toggle.check()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await open.click()
    await expect(toggle).not.toBeChecked()
    await toggle.check()
    await dialog.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(open).toBeFocused()
    await open.click()
    await expect(toggle).toBeChecked()
    await toggle.uncheck()
    await dialog.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(open).toBeFocused()
    expect(calls).toEqual(['GET', 'GET', 'PUT', 'GET', 'PUT'])
    expect(enabled).toBe(false)
  })
}

test('a lost preparation save can be checked without another write, and session expiry returns to sign-in',
  async ({ page }) => {
    let writes = 0
    let expire = false
    await page.route(channel + '/preparation-settings', route => {
      if (expire) return route.fulfill({ status: 401 })
      if (route.request().method() === 'GET') return route.fulfill({ json: { enabled: writes > 0 } })
      writes++
      return route.abort('timedout')
    })
    await page.goto('/#channels/8/events')
    const open = page.getByRole('button', { name: 'Automatic draft preparation' })
    await open.click()
    const dialog = page.getByRole('dialog')
    const toggle = dialog.getByRole('checkbox')
    await toggle.check()
    await dialog.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(dialog.getByRole('alert')).toContainText('Could not confirm the save')
    await dialog.getByRole('button', { name: 'Check saved settings' }).click()
    await expect(toggle).toBeChecked()
    expect(writes).toBe(1)
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    expire = true
    await open.click()
    await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
  })
