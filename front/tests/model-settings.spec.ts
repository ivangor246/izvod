import { expect, test } from '@playwright/test'
import type { ModelSelection } from '../src/api'

const endpoint = '**/api/v1/settings/model'
const probeEndpoint = '**/api/v1/settings/model/test'

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [] }))
})

test('owner selects each provider, tests the saved model explicitly and clears the selection', async ({ page }) => {
  let saved: ModelSelection | null = null
  let writes = 0
  let probes = 0
  await page.route(endpoint, route => {
    const request = route.request()
    if (request.method() === 'DELETE') {
      saved = null
      return route.fulfill({ status: 204 })
    }
    if (request.method() === 'PUT') {
      const selection = request.postDataJSON()
      saved = { provider: selection.provider, model: selection.model.trim() }
      writes++
    }
    return route.fulfill({ json: saved })
  })
  await page.route(probeEndpoint, route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBeNull()
    probes++
    return route.fulfill({ status: 204 })
  })

  await page.goto('/')
  const open = page.getByRole('button', { name: 'AI model' })
  await open.click()
  const dialog = page.getByRole('dialog')
  const provider = dialog.getByLabel('Provider', { exact: true })
  const id = dialog.getByLabel('Model ID')
  const save = dialog.getByRole('button', { name: 'Save', exact: true })
  const probe = dialog.getByRole('button', { name: 'Test saved model' })
  await expect(dialog.getByText('No model selected.')).toBeVisible()
  await expect(probe).toHaveCount(0)
  await save.click()
  await expect(provider).toBeFocused()

  const selections = ['openai', 'anthropic', 'deepseek', 'yandex', 'ollama']
  for (const choice of selections) {
    await provider.selectOption(choice)
    await expect(id).toHaveValue('')
    await id.fill(' ')
    await save.click()
    await expect(id).toHaveAttribute('aria-invalid', 'true')
    await id.fill(' local-model ')
    if (writes) await expect(probe).toBeDisabled()
    await save.click()
    await expect(dialog.getByRole('status')).toHaveText('Model selection saved.')
    await expect(id).toHaveValue('local-model')
    expect(saved).toEqual({ provider: choice, model: 'local-model' })
  }
  expect(writes).toBe(selections.length)
  expect(probes).toBe(0)
  await probe.click()
  await expect(dialog.getByRole('status')).toContainText('returned a text reply')
  expect(probes).toBe(1)
  await id.fill('unsaved')
  await expect(probe).toBeDisabled()
  await page.keyboard.press('Escape')
  await expect(open).toBeFocused()
  await open.click()
  await expect(id).toHaveValue('local-model')
  await dialog.getByRole('button', { name: 'Clear selection' }).click()
  await expect(dialog.getByRole('status')).toHaveText('Model selection cleared.')
  await expect(probe).toHaveCount(0)
  expect(saved).toBeNull()
})

test('probe errors allow retry and reflect a selection removed in another session', async ({ page }) => {
  let status = 503
  await page.route(endpoint, route => route.fulfill({ json: { provider: 'yandex', model: 'test-model' } }))
  await page.route(probeEndpoint, route => route.fulfill({ status }))
  await page.goto('/')
  await page.getByRole('button', { name: 'AI model' }).click()
  const probe = page.getByRole('button', { name: 'Test saved model' })
  const error = page.getByRole('alert')
  await probe.click()
  await expect(error).toContainText('provider key')
  status = 422
  await probe.click()
  await expect(error).toContainText('gpt://')
  status = 502
  await probe.click()
  await expect(error).toContainText('Could not confirm a reply')
  status = 504
  await probe.click()
  await expect(error).toContainText('IZVOD_MODEL_TIMEOUT_SECONDS')
  status = 409
  await probe.click()
  await expect(error).toContainText('no selected model')
  await expect(probe).toHaveCount(0)
  await expect(page.getByLabel('Model ID')).toHaveValue('')
})

test('owner reloads an unconfirmed write and returns to sign-in when the session expires', async ({ page }) => {
  let saved: ModelSelection | null = null
  let reads = 0
  let writes = 0
  await page.route(endpoint, route => {
    if (route.request().method() === 'GET') {
      return ++reads === 1 ? route.fulfill({ status: 500 }) : route.fulfill({ json: saved })
    }
    if (route.request().method() === 'PUT') {
      writes++
      saved = route.request().postDataJSON()
      return route.abort('timedout')
    }
    return route.fulfill({ status: 401 })
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'AI model' }).click()
  await page.getByRole('button', { name: 'Try again' }).click()
  await page.getByLabel('Provider', { exact: true }).selectOption('ollama')
  const id = page.getByLabel('Model ID')
  await id.fill('test-model')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await page.getByRole('button', { name: 'Check saved settings' }).click()
  await expect(id).toHaveValue('test-model')
  expect(writes).toBe(1)
  await page.getByRole('button', { name: 'Clear selection' }).click()
  await expect(page.getByLabel('Owner password')).toBeVisible()
})
