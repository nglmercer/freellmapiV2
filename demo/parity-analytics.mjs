import { expect } from '@playwright/test'

export async function run(page) {
  const reads = []
  page.on('request', request => {
    const url = new URL(request.url())
    if (url.pathname.startsWith('/api/analytics/')) reads.push([url.searchParams.get('range'), url.pathname.split('/').pop()])
  })
  await page.goto('/analytics')
  for (const [range, count] of [['7d', 3], ['24h', 2], ['30d', 4]]) {
    const choice = page.getByRole('button', { name: range, exact: true })
    if (range !== '7d') await choice.click()
    await expect(choice).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('.stats strong').first()).toHaveText(String(count))
    await expect(page.getByText('Fixture timeout')).toBeVisible()
    await expect(page.getByText('local-alpha')).toBeVisible()
    await expect(page.getByText('local-beta')).toHaveCount(range === '24h' ? 0 : 1)
    await expect(page.getByText('local-gamma')).toHaveCount(range === '30d' ? 1 : 0)
    await expect(page.locator('polyline')).toHaveCount(2)
    expect(reads.filter(([r]) => r === range).map(([, path]) => path).sort()).toEqual([
      'by-model', 'by-platform', 'error-distribution', 'errors', 'summary', 'timeline',
    ])
  }
  await page.locator('summary').click()
  await expect(page.locator('details tbody tr').first()).toBeVisible()
  await page.route('**/api/analytics/by-model?*', r => r.fulfill({ status: 500, json: {} }), { times: 1 })
  await page.getByText('7d', { exact: true }).click()
  await expect(page.getByRole('alert')).toBeVisible()
  await expect(page.getByText('Fixture timeout')).toBeVisible()
  await page.getByRole('button', { name: 'Reload' }).click()
  await expect(page.getByText('local-alpha')).toBeVisible()
  await page.evaluate(() => {
    localStorage.removeItem('freellmapi.lang')
    localStorage.setItem('i18n_lng', 'es')
  })
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Analíticas' })).toBeVisible()
}
