import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
import { join } from 'node:path'

export async function run(page) {
  const evidence = process.env.DASHBOARD_EVIDENCE
  if (evidence) mkdirSync(evidence, { recursive: true })
  for (const route of ['playground', 'media', 'keys', 'providers', 'fallback', 'models', 'analytics', 'setup']) {
    await page.goto('/' + route)
    await page.waitForLoadState('networkidle')
    const text = await page.locator('body').innerText()
    assert(text.length > 20 && !text.includes('This page could not be loaded'), route)
    const untranslated = /(?:^|\s)(?:app|auth|analytics|media|playground|providers|providerModels|keys|wizard|setup|fallback|metadata|sources|play|manage|explore)\.[A-Za-z_]+|{{[^}]+}}/
    assert.doesNotMatch(text, untranslated)
    const controls = await page.locator('button, input, textarea, select, summary, [role=combobox]').count()
    console.log(route, controls, text.slice(0, 150).replaceAll('\n', ' '))
    if (evidence) await page.screenshot({ path: join(evidence, route + '.png'), fullPage: true })
    await page.setViewportSize({ width: 390, height: 844 })
    if (evidence) await page.screenshot({ path: join(evidence, route + '-mobile.png'), fullPage: true })
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
    assert(overflow <= 1, route + ' mobile overflow ' + overflow)
    await page.setViewportSize({ width: 320, height: 760 })
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), route + ' at 320px')
    await page.getByRole('button', { name: 'ES', exact: true }).click()
    assert.equal(await page.locator('html').getAttribute('lang'), 'es')
    assert.doesNotMatch(await page.locator('body').innerText(), untranslated)
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), route + ' in Spanish')
    await page.getByRole('button', { name: 'EN', exact: true }).click()
    await page.setViewportSize({ width: 1280, height: 800 })
  }
}
