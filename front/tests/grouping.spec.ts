import { expect, test, type Page } from '@playwright/test'

const channel = '**/api/v1/channels/7'
const list = channel + '/materials?*'
const events = channel + '/events'
const large = '9007199254740999'

function rows(ids: string[]) {
  return '[' + ids.map(id => `{"id":${id},"title":"Story ${id}","article_url":"https://source.example/${id}"}`) + ']'
}

function checkbox(page: Page, id: string) {
  return page.getByRole('checkbox', { name: `Select material · Story ${id} · #${id}`, exact: true })
}

test.beforeEach(async ({ page }) => {
  await page.route('**/api/v1/channels', route => route.fulfill({ json: [{ id: 7, name: 'Botany', topic: 'Plants' }] }))
})

test('selection spans pages and the owner can edit the model proposal before saving', async ({ page }) => {
  const contentType = 'application/json'
  const event = '9007199254740997'
  let previews = 0
  let saves = 0
  await page.route(list, route => {
    const before = new URL(route.request().url()).searchParams.get('before_id')
    const ids = before ? ['1'] : [large, ...Array.from({ length: 20 }, (_, i) => String(20 - i))]
    return route.fulfill({ contentType, body: rows(ids) })
  })
  await page.route(events + '/preview', route => {
    expect(route.request().method()).toBe('POST')
    expect(route.request().postData()).toBe(`{"material_ids":[${large},20,1]}`)
    previews++
    return route.fulfill({ contentType, body: `{"groups":[[1],[20,${large}]]}` })
  })
  await page.route(events, route => {
    expect(route.request().postData()).toBe(`{"groups":[[${large},1],[20]]}`)
    saves++
    return route.fulfill({ status: 201, contentType,
      body: `[{"id":${event},"material_ids":[1,${large}]},{"id":5,"material_ids":[20]}]` })
  })
  await page.goto('/#channels/7/materials')
  await checkbox(page, large).check()
  await checkbox(page, '20').check()
  await page.getByRole('button', { name: 'Next page' }).click()
  await checkbox(page, '1').check()
  await page.getByRole('button', { name: 'Group selected materials (3/8)' }).click()
  const dialog = page.getByRole('dialog')
  expect(previews).toBe(0)
  expect(saves).toBe(0)
  await dialog.getByRole('button', { name: 'Suggest groups with AI' }).click()
  const first = dialog.getByRole('combobox', { name: 'Story ' + large + ' · #' + large })
  await expect(first).toHaveValue('1')
  await expect(dialog.getByRole('combobox', { name: 'Story 1 · #1', exact: true })).toHaveValue('0')
  await first.selectOption('0')
  expect(saves).toBe(0)
  await dialog.getByRole('button', { name: 'Save groups (2)' }).click()
  const saved = dialog.getByRole('link', { name: 'Event #' + event })
  await expect(saved).toHaveAttribute('href', '#channels/7/events/' + event)
  await dialog.getByRole('button', { name: 'Close' }).click()
  await expect(page.getByRole('button', { name: 'Group selected materials (0/8)' })).toBeDisabled()
  expect(previews).toBe(1)
  expect(saves).toBe(1)
})

test('an uncertain save retries the identical manual grouping without contacting the model', async ({ page }) => {
  const bodies: (string | null)[] = []
  const ids = Array.from({ length: 9 }, (_, i) => String(i + 1))
  await page.route(list, route => route.fulfill({ contentType: 'application/json', body: rows(ids) }))
  await page.route(events + '/preview', () => { throw new Error('Unexpected model request') })
  await page.route(events, route => {
    bodies.push(route.request().postData())
    return bodies.length === 1 ? route.abort('timedout') : route.fulfill({ json: [{ id: 42, material_ids: [1] }] })
  })
  await page.goto('/#channels/7/materials')
  for (const id of ids.slice(0, 8)) await checkbox(page, id).check()
  await expect(checkbox(page, '9')).toBeDisabled()
  await page.getByRole('button', { name: 'Clear selection' }).click()
  await checkbox(page, '1').check()
  await page.getByRole('button', { name: 'Group selected materials (1/8)' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('button', { name: 'Suggest groups with AI' })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Save groups (1)' }).click()
  await expect(dialog.getByRole('alert')).toContainText('Could not confirm the save')
  await expect(dialog.getByRole('combobox')).toBeDisabled()
  await dialog.getByRole('button', { name: 'Retry the same groups (1)' }).click()
  await expect(dialog.getByRole('link', { name: 'Event #42' })).toBeVisible()
  expect(bodies).toEqual(['{"groups":[[1]]}', '{"groups":[[1]]}'])
})

test('a failed preview preserves manual choices and a membership conflict reloads the list', async ({ page }) => {
  let reads = 0
  await page.route(list, route => {
    reads++
    return route.fulfill({ contentType: 'application/json', body: rows(['2', '1']) })
  })
  await page.route(events + '/preview', route => route.fulfill({ status: 502 }))
  await page.route(events, route => {
    expect(route.request().postData()).toBe('{"groups":[[2,1]]}')
    return route.fulfill({ status: 409 })
  })
  await page.goto('/#channels/7/materials')
  await checkbox(page, '2').check()
  await checkbox(page, '1').check()
  await page.getByRole('button', { name: 'Group selected materials (2/8)' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('combobox', { name: 'Story 1 · #1' }).selectOption('0')
  await dialog.getByRole('button', { name: 'Suggest groups with AI' }).click()
  await expect(dialog.getByRole('alert')).toContainText('Could not get a grouping suggestion')
  await dialog.getByRole('button', { name: 'Save groups (1)' }).click()
  await expect(dialog.getByRole('alert')).toContainText('overlaps')
  await expect(dialog.getByRole('button', { name: 'Save groups (1)' })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Reload materials' }).click()
  await expect(checkbox(page, '1')).not.toBeChecked()
  expect(reads).toBe(2)
})
