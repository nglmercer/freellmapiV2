// The same user actions can be replayed against the built React reference via DASHBOARD_DIST.
import { expect } from '@playwright/test'

export async function run(page) {
  const button = name => page.getByRole('button', { name, exact: true })
  const checks = {
    async setup() {
      await button('Get Started').click()
      await expect(page.getByText('Add Provider Keys', { exact: true })).toBeVisible()
    },
    async playground() {
      let payload
      await page.route('**/v1/chat/completions', route => {
        payload = route.request().postDataJSON()
        return route.fulfill({
          contentType: 'text/event-stream',
          body: 'data: {"choices":[{"index":0,"delta":{"content":"Baseline response"}}]}\n\ndata: [DONE]\n\n',
        })
      })
      await page.locator('input[type=file]').setInputFiles({
        name: 'brief.txt', mimeType: 'text/plain', buffer: Buffer.from('Project notes'),
      })
      await expect(page.getByText(/brief\.txt/).first()).toBeVisible()
      await page.getByPlaceholder(/Type a message/).fill('Read these')
      await button('Send').click()
      await expect(page.getByText('Baseline response')).toBeVisible()
      expect(payload.stream).toBe(true)
      expect(payload.model).toBeUndefined()
      expect(payload.provider).toBeUndefined()
      expect(JSON.stringify(payload.messages)).toContain('Project notes')
    },
    async media() {
      await page.getByText('Declared models', { exact: true }).first().click()
      await expect(button('Declare')).toBeVisible()
    },
    async keys() {
      await button('Create key').click()
      await page.locator('#api-key-name').fill('local-app')
    },
    async providers() {
      await button('Add provider').click()
      await page.getByPlaceholder('My Local Server').fill('local')
      await expect(page.getByText('Timeout (ms)', { exact: true })).toBeVisible()
    },
    async fallback() {
      await button('Configure providers').first().click()
      await expect(page.getByRole('searchbox').or(page.getByPlaceholder(/Search provider/i)).first()).toBeVisible()
    },
    async models() {
      for (const tab of ['Sources', 'Match review', 'Routing simulator']) {
        await button(tab).click()
        await expect(button(tab)).toHaveAttribute('aria-pressed', 'true')
      }
    },
    async analytics() {
      await button('30d').click()
      await expect(page.getByText('local-gamma')).toBeVisible()
      await button('24h').click()
      await expect(page.getByText('local-gamma')).toHaveCount(0)
      await expect(page.getByText('Fixture timeout')).toBeVisible()
    },
  }
  const failures = []
  page.setDefaultTimeout(5000)
  for (const [route, check] of Object.entries(checks)) {
    await page.goto('/' + route)
    try {
      await check()
      console.log('PASS reference action', route)
    } catch (error) {
      console.error(route, error.message.slice(0, 400))
      failures.push(route)
    }
  }
  expect(failures).toEqual([])
}
