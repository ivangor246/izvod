import { expect, test } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const event = channel + '/events/12'
const path = '/#channels/7/events/12'
const source = '9007199254740999'
const contentType = 'application/json'
const evidence = {
  report: {
    claim: 'The orchid flowered', reason: 'The original log and a later account agree.', score: null,
    provider: 'ollama', model: 'fixture', checked_at: '2026-04-12T03:00:00Z',
    sources: [
      { material_id: 7, article_url: 'https://source.example/log', origin_id: 7, role: 'primary' },
      { material_id: source, article_url: 'https://source.example/wire', origin_id: 7, role: 'supporting' },
    ],
  },
  authoritative_material_ids: [source], total_materials: 3, policy_accepted: false,
}

function report(complete = false) {
  return JSON.stringify(complete ? {
    ...evidence, report: { ...evidence.report, score: 0 }, total_materials: 2, policy_accepted: true,
  } : evidence).replaceAll('"' + source + '"', source)
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
  await page.route(event, route => route.fulfill({ contentType, body: `{"id":12,"material_ids":[7,${source}]}` }))
})

test('an explicit evidence check displays citations, coverage and the server policy decision', async ({ page }) => {
  const methods: string[] = []
  await page.route(event + '/evidence', route => {
    const method = route.request().method()
    methods.push(method)
    if (method === 'GET') return route.fulfill({ status: 404 })
    expect(route.request().postData()).toBeNull()
    return route.fulfill({ contentType, body: report(true) })
  })
  await page.goto(path)
  await expect(page.getByText('No saved evidence report.')).toBeVisible()
  expect(methods).toEqual(['GET'])
  await page.getByRole('button', { name: 'Check evidence', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'The orchid flowered' })).toBeVisible()
  await expect(page.getByText('Requirements met')).toBeVisible()
  await expect(page.getByText('0/100')).toBeVisible()
  const citation = page.getByRole('listitem').filter({ has: page.getByText('Material #' + source + ' · Supporting') })
  await expect(citation.getByRole('link')).toHaveAttribute('href', 'https://source.example/wire')
  await expect(citation.getByText('Original reporting: material #7')).toBeVisible()
  await expect(citation.getByText('Trusted feed')).toBeVisible()
  expect(methods).toEqual(['GET', 'POST'])
})

test('reading a saved report after a lost check response does not run the model again', async ({ page }) => {
  let writes = 0
  await page.route(event + '/evidence', route => {
    if (route.request().method() === 'GET') return route.fulfill({ contentType, body: report(writes > 0) })
    writes++
    return route.abort('timedout')
  })
  await page.goto(path)
  await expect(page.getByText('2 / 3')).toBeVisible()
  await expect(page.getByText('No score reported')).toBeVisible()
  await expect(page.getByText('Requirements not met')).toBeVisible()
  await page.getByRole('button', { name: 'Check evidence again' }).click()
  await expect(page.getByRole('alert')).toContainText('whether the new report was saved')
  await page.getByRole('button', { name: 'Reload saved report' }).click()
  await expect(page.getByText('Requirements met')).toBeVisible()
  expect(writes).toBe(1)
})

test('a membership conflict reloads the event and an expired evidence session opens sign-in', async ({ page }) => {
  let members = [7]
  let checks = 0
  await page.route(event, route => route.fulfill({ json: { id: 12, material_ids: members } }))
  await page.route(event + '/evidence', route => {
    if (route.request().method() === 'GET') return route.fulfill({ status: 404 })
    members = [7, 9]
    return route.fulfill({ status: ++checks === 1 ? 409 : 401 })
  })
  await page.goto(path)
  const check = page.getByRole('button', { name: 'Check evidence', exact: true })
  await check.click()
  await expect(page.getByRole('alert')).toContainText('materials may have changed')
  await page.getByRole('button', { name: 'Reload saved report' }).click()
  await expect(page.getByRole('button', { name: 'Material #9' })).toBeVisible()
  await check.click()
  await expect(page.getByLabel('Owner password', { exact: true })).toBeVisible()
})

test('the policy editor saves a score only for the threshold rule', async ({ page }) => {
  let policy: { mode: string; percent?: number } = { mode: 'primary_or_corroborated' }
  const writes: typeof policy[] = []
  await page.route(channel + '/evidence-policy', route => {
    if (route.request().method() === 'PUT') {
      policy = route.request().postDataJSON()
      writes.push(policy)
    }
    return route.fulfill({ json: policy })
  })
  await page.goto('/')
  const open = page.getByRole('button', { name: 'Evidence policy: Botany' })
  const rule = page.getByLabel('Required evidence')
  const threshold = page.getByRole('spinbutton')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await open.click()
  await expect(rule).toHaveValue('primary_or_corroborated')
  await rule.selectOption('minimum_score')
  await threshold.fill('101')
  await save.click()
  await expect(threshold).toBeFocused()
  expect(writes).toEqual([])
  await threshold.fill('0')
  await save.click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await open.click()
  await expect(threshold).toHaveValue('0')
  await rule.selectOption('two_independent_sources')
  await expect(threshold).toHaveCount(0)
  await save.click()
  await expect(page.getByRole('status')).toContainText('Evidence policy saved')
  expect(writes).toEqual([{ mode: 'minimum_score', percent: 0 }, { mode: 'two_independent_sources' }])
})
