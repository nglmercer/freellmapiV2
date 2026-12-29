// No HTTP mocks. Read the packaged projection through the actual Rust dashboard.
import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect } from '@playwright/test'

export async function run(page) {
  const proof = process.env.DASHBOARD_EVIDENCE
  if (proof) mkdirSync(proof, { recursive: true })
  const mobile = async () => {
    await page.setViewportSize({ width: 320, height: 780 })
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(1)
    await page.setViewportSize({ width: 1280, height: 800 })
  }
  const open = async (es = false) => {
    await page.goto('/models')
    await page.getByLabel(es ? 'Buscar modelos y aliases' : 'Search models and aliases').fill('Index fixture')
    await page.getByText('Index fixture A', { exact: true }).click()
    await page.getByText(es ? 'Métricas y rendimiento local' : 'Metrics and local performance', { exact: true }).first().click()
  }
  await open()
  const evidence = page.getByRole('region', { name: 'Model Index' })
  await expect(evidence).toContainText('180.84 tok/s')
  await expect(evidence).toContainText('731 ms')
  await expect(evidence).toContainText('128,000')
  const id = 'bd7034ed39281e489bf9b6b418c817526263ccdb1febf7adc80bb0bf452f5828'
  const home = 'https://remakelive.github.io/model-index/'
  await expect(evidence.getByRole('link', { name: /Model Index/ })).toHaveAttribute('href', home + '#model/' + id)
  await expect(evidence.getByRole('link', { name: /Contribute evidence/ })).toHaveAttribute('href', home + '#contribute/' + id)
  const release = evidence.getByText('claude-haiku-5.5 [2026-12-16, max]')
  await release.focus()
  await page.keyboard.press('Enter')
  await expect(evidence.getByText('long agentic')).toBeVisible()
  await expect(evidence.locator('progress:visible')).toHaveCount(7)
  if (proof) {
    await evidence.evaluate(element => window.scrollBy(0, element.getBoundingClientRect().top - 125))
    await evidence.screenshot({ path: join(proof, 'model-index.png') })
  }
  await mobile()
  await page.getByLabel('Compare openrouter · anthropic/claude-haiku-5.5').check()
  await page.getByText('Index fixture B', { exact: true }).click()
  await page.getByLabel('Compare openrouter · anthropic/claude-opus-5.5').check()
  await page.getByRole('button', { name: 'Compare selected' }).click()
  const dialog = page.getByRole('dialog')
  const row = dialog.getByRole('row').filter({ hasText: /2026-12-16.*long agentic/ })
  await expect(row.locator('td strong')).toHaveCount(2)
  await expect(dialog.getByText(/claude-haiku-5-5-xhigh-effort/).first()).toBeVisible()
  await expect(dialog.getByText(/claude-haiku-5-5-max-effort/).first()).toBeVisible()
  await mobile()
  await page.keyboard.press('Escape')
  await page.evaluate(() => localStorage.setItem('freellmapi.lang', 'es'))
  await open(true)
  await expect(evidence).toContainText('Máximo de tokens de salida')
  await expect(evidence).toContainText('180,84 tok/s')
  await mobile()
  if (proof) {
    await page.setViewportSize({ width: 320, height: 1600 })
    await evidence.evaluate(element => window.scrollBy(0, element.getBoundingClientRect().top - 125))
    await evidence.screenshot({ path: join(proof, 'model-index-es-mobile.png') })
  }
}
